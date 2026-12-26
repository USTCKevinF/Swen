// One pool per process. Credentials and cancellation belong to one request only.
use futures_util::StreamExt;
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::ipc::Channel;
use tauri_plugin_http::reqwest::{redirect::Policy, Client};
use tokio::sync::oneshot;

pub(crate) static CLIENT: Lazy<Client> = Lazy::new(|| {
    Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .pool_idle_timeout(Duration::from_secs(90))
        .pool_max_idle_per_host(3)
        .redirect(Policy::none())
        .build()
        .expect("HTTP client")
});
type Pending = HashMap<String, (String, oneshot::Sender<()>)>;
static ACTIVE: Lazy<Mutex<Pending>> = Lazy::new(Default::default);
static LAST_USE: Lazy<Mutex<Option<Instant>>> = Lazy::new(Default::default);

#[tauri::command]
pub async fn warm_chat() {
    // Only a known read-only endpoint, without a key, prompt, or inference.
    let Ok(book) = crate::profiles::book() else {
        return;
    };
    if !book
        .active_profile()
        .is_some_and(|p| p.url == crate::config::ORIGIN)
    {
        return;
    }
    {
        let mut last = LAST_USE.lock().unwrap();
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(65)) {
            return;
        }
        *last = Some(Instant::now());
    }
    let _ = CLIENT
        .head("https://openrouter.ai/")
        .timeout(Duration::from_secs(4))
        .send()
        .await;
}

#[tauri::command]
pub fn cancel_stream(window: tauri::WebviewWindow, id: String) {
    let mut active = ACTIVE.lock().unwrap();
    if active.get(window.label()).is_some_and(|pair| pair.0 == id) {
        if let Some((_, tx)) = active.remove(window.label()) {
            let _ = tx.send(());
        }
    }
}

#[derive(Default)]
struct Stream {
    pending: Vec<u8>,
    data: String,
    complete: bool,
    finish: Option<String>,
    body: bool,
    tokens: Option<u64>,
    reasoning: u64,
    provider: Option<String>,
}

impl Stream {
    fn push(
        &mut self,
        bytes: &[u8],
        emit: &mut impl FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        self.pending.extend_from_slice(bytes);
        let mut offset = 0;
        while let Some(n) = self.pending[offset..].iter().position(|&x| x == b'\n') {
            let line = std::str::from_utf8(&self.pending[offset..offset + n])
                .map_err(|_| "流式响应不是有效的 UTF-8")?
                .trim_end_matches('\r');
            offset += n + 1;
            if line.is_empty() {
                self.dispatch(emit)?;
                if self.complete {
                    break;
                }
            } else if let Some(value) = line.strip_prefix("data:") {
                if !self.data.is_empty() {
                    self.data.push('\n')
                }
                self.data.push_str(value.strip_prefix(' ').unwrap_or(value));
            } else if line.starts_with('{') && self.data.is_empty() {
                self.data.push_str(line);
                self.dispatch(emit)?;
            }
        }
        self.pending.drain(..offset);
        if self.pending.len() + self.data.len() > 8 * 1024 * 1024 {
            return Err("单条响应过大".into());
        }
        Ok(())
    }
    fn dispatch(
        &mut self,
        emit: &mut impl FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        let raw = std::mem::take(&mut self.data);
        match raw.trim() {
            "" => return Ok(()),
            "[DONE]" => {
                self.complete = true;
                return Ok(());
            }
            _ => {}
        }
        let v: Value =
            serde_json::from_str(&raw).map_err(|_| "无法解析流式响应，请检查 API 格式")?;
        if !v["error"].is_null() {
            return Err("服务返回了流式错误，请检查模型与接入配置".into());
        }
        if let Some(p) = v["provider"].as_str() {
            self.provider = Some(p.to_owned());
        }
        if let Some(t) = v["usage"]["completion_tokens"].as_u64() {
            self.tokens = Some(t);
        }
        if let Some(t) = v["usage"]["completion_tokens_details"]["reasoning_tokens"].as_u64() {
            self.reasoning = t;
        }
        let c = &v["choices"][0];
        if let Some(s) = c["delta"]["content"]
            .as_str()
            .or_else(|| c["message"]["content"].as_str())
        {
            if !s.is_empty() {
                self.body |= !s.trim().is_empty();
                emit(s)?;
            }
        }
        if let Some(r) = c["finish_reason"].as_str() {
            if r != "stop" && r != "length" {
                return Err(format!(
                    "请求提前结束 ({})",
                    r.chars().take(45).collect::<String>()
                ));
            }
            self.finish = Some(r.to_owned())
        }
        Ok(())
    }
    fn end(&mut self, emit: &mut impl FnMut(&str) -> Result<(), String>) -> Result<(), String> {
        if !self.complete {
            self.push(b"\n\n", emit)?;
        }
        if !self.complete && self.finish.is_none() {
            return Err("连接已中断，回答可能不完整".into());
        }
        if !self.body {
            return Err("没有收到正文，请检查模型或输出上限".into());
        }
        Ok(())
    }
}
async fn stream_chat(
    url: String,
    key: String,
    body: Value,
    mut send: impl FnMut(Value) -> Result<(), String>,
) -> Result<Value, String> {
    let start = Instant::now();
    let mut r = CLIENT.post(&url).json(&body);
    if !key.trim().is_empty() {
        r = r.bearer_auth(key.trim())
    }
    if url.starts_with("https://openrouter.ai/") {
        *LAST_USE.lock().unwrap() = Some(Instant::now());
    }
    let response = r.send().await.map_err(|e| {
        if e.is_timeout() {
            "连接超时"
        } else {
            "请求失败，请检查地址和网络"
        }
    })?;
    if !response.status().is_success() {
        return Err(format!(
            "HTTP {}，请检查地址、密钥和模型设置",
            response.status().as_u16()
        ));
    }
    let head = start.elapsed().as_millis();
    let mut bytes = response.bytes_stream();
    let mut state = Stream::default();
    let mut first = None;
    let mut t40 = None;
    let mut chars = 0;
    let mut initial = 0;
    let mut last = 0;
    let mut output = |s: &str| {
        let n = s.chars().filter(|c| !c.is_whitespace()).count();
        if n > 0 {
            last = start.elapsed().as_millis();
            if first.is_none() {
                first = Some(last);
                initial = n;
            }
            chars += n;
            if chars >= 40 && t40.is_none() {
                t40 = Some(last)
            }
        }
        send(json!({"text":s}))
    };
    while let Some(part) = tokio::time::timeout(Duration::from_secs(90), bytes.next())
        .await
        .map_err(|_| "响应超时")?
    {
        let part = part.map_err(|_| "网络连接中断")?;
        state.push(&part, &mut output)?;
        if state.complete {
            break;
        }
    }
    state.end(&mut output)?;
    drop(output);
    // A usage / [DONE] trailer may arrive before the last HTTP frame.
    // Consume it for connection reuse without blocking the UI on a stalled peer.
    if state.complete {
        let _ = tokio::time::timeout(Duration::from_millis(100), async {
            while bytes.next().await.is_some() {}
        })
        .await;
    }
    let span = last.saturating_sub(first.unwrap_or(last));
    let cps = if span >= 10 {
        Some((chars - initial) * 1000 / span as usize)
    } else {
        None
    };
    Ok(
        json!({"headerMs":head,"firstMs":first,"fortyMs":t40,"lastMs":last,"chars":chars,
        "cps":cps,"completionTokens":state.tokens,"reasoningTokens":state.reasoning,
        "provider":state.provider,"truncated":state.finish.as_deref()==Some("length")}),
    )
}

#[tauri::command]
pub async fn receive_stream(
    window: tauri::WebviewWindow,
    id: String,
    url: String,
    api_key: String,
    provider_id: String,
    prompt: Value,
    on_event: Channel<Value>,
) -> Result<(), String> {
    let label = window.label().to_owned();
    let base = url
        .strip_suffix("/chat/completions")
        .ok_or("请求地址无效")?;
    let api_key = crate::profiles::key_for(
        &label,
        &provider_id,
        base,
        api_key,
        prompt["model"].as_str(),
    )?;
    let (tx, rx) = oneshot::channel();
    ACTIVE
        .lock()
        .unwrap()
        .insert(label.clone(), (id.clone(), tx));
    let result = tokio::select! {
        biased;
        _=rx=>Err("请求已取消".to_owned()),
        v=tokio::time::timeout(Duration::from_secs(300),stream_chat(url,api_key,prompt,
             |event|on_event.send(event).map_err(|_|"窗口已关闭".to_string())))=>v.map_err(|_|"请求超时".to_owned()).and_then(|r|r)
    };
    {
        let mut m = ACTIVE.lock().unwrap();
        if m.get(&label).is_some_and(|x| x.0 == id) {
            m.remove(&label);
        }
    }
    let end = match result {
        Ok(metrics) => json!({"metrics":metrics}),
        Err(error) => json!({"error":error}),
    };
    on_event.send(end).map_err(|_| "窗口已关闭".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_splits() {
        let data=concat!(": keep-alive\r\n\r\n","data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"隐藏\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"中文🍵\"}}]}\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"[DONE]也可作为正文\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"completion_tokens\":32}}\n\ndata: [DONE]").as_bytes();
        for i in 0..=data.len() {
            let mut s = Stream::default();
            let mut answer = String::new();
            let mut f = |t: &str| {
                answer.push_str(t);
                Ok(())
            };
            s.push(&data[..i], &mut f).unwrap();
            s.push(&data[i..], &mut f).unwrap();
            s.end(&mut f).unwrap();
            assert_eq!(answer, "中文🍵[DONE]也可作为正文");
            assert_eq!(s.tokens, Some(32));
        }
    }
    #[test]
    fn errors_do_not_fake_success() {
        for b in [
            "data: [DONE]\n\n",
            "data: {bad}\n\n",
            "data: {\"error\":{}}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n",
        ] {
            let mut s = Stream::default();
            assert!(s
                .push(b.as_bytes(), &mut |_| Ok(()))
                .and_then(|_| s.end(&mut |_| Ok(())))
                .is_err());
        }
    }
}
