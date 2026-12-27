use crate::http::CLIENT;
use futures_util::StreamExt;
use once_cell::sync::Lazy;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::ipc::Channel;
use tokio::sync::oneshot;

type Pending = HashMap<String, (String, oneshot::Sender<()>)>;
static ACTIVE: Lazy<Mutex<Pending>> = Lazy::new(Default::default);
type WarmTimes = HashMap<&'static str, Instant>;
static LAST_USE: Lazy<Mutex<WarmTimes>> = Lazy::new(Default::default);

// Never guess a destination from a user-supplied URL. Only preconnect to
// exact official endpoints, with no credentials, body, redirects or inference.
fn warm_url(base: &str) -> Option<&'static str> {
    match base {
        crate::config::ORIGIN => Some("https://openrouter.ai/"),
        crate::profiles::DEEP | "https://api.deepseek.com/v1" => Some("https://api.deepseek.com/"),
        "https://dashscope.aliyuncs.com/compatible-mode/v1" => {
            Some("https://dashscope.aliyuncs.com/")
        }
        "https://ark.cn-beijing.volces.com/api/v3" => Some("https://ark.cn-beijing.volces.com/"),
        _ => None,
    }
}
fn reserve_warm(times: &mut WarmTimes, origin: &'static str, now: Instant) -> bool {
    if times
        .get(origin)
        .is_some_and(|last| now.duration_since(*last) < Duration::from_secs(65))
    {
        return false;
    }
    times.insert(origin, now);
    true
}

#[tauri::command]
pub async fn warm_chat() {
    let Ok(book) = crate::profiles::load_active_profile() else {
        return;
    };
    let Some(origin) = book.active_profile().and_then(|p| warm_url(&p.url)) else {
        return;
    };
    if !reserve_warm(&mut LAST_USE.lock().unwrap(), origin, Instant::now()) {
        return;
    }
    let _ = CLIENT
        .head(origin)
        .timeout(Duration::from_secs(4))
        .send()
        .await;
}

#[tauri::command]
pub fn cancel_stream(window: tauri::WebviewWindow, id: String) {
    cancel_if_current(window.label(), &id);
}

fn cancel_if_current(label: &str, id: &str) {
    let mut active = ACTIVE.lock().unwrap();
    if active.get(label).is_some_and(|(current, _)| current == id) {
        // Dropping the sender wakes the corresponding receiver.
        active.remove(label);
    }
}

// Register before the first poll, including any wait for Keychain. Replacing
// the sender cancels only the previous request in this window.
async fn run_active<T>(
    label: &str,
    id: &str,
    job: impl std::future::Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let (tx, rx) = oneshot::channel();
    ACTIVE
        .lock()
        .unwrap()
        .insert(label.to_owned(), (id.to_owned(), tx));
    let result = tokio::select! {
        biased;
        _ = rx => Err("请求已取消".to_owned()),
        result = tokio::time::timeout(Duration::from_secs(300), job) =>
            result.unwrap_or_else(|_| Err("请求超时".to_owned())),
    };
    cancel_if_current(label, id);
    result
}

// Bound only the aggregation buffer. A larger, indivisible provider delta
// goes straight to the channel, just as it did before batching.
const MAX_BATCH_BYTES: usize = 4096;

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

    // One HTTP read (or EOF). Tauri 2.2 fetches each channel message in a
    // separate IPC call. Combine already available deltas, never wait for more.
    fn deliver(
        &mut self,
        part: Option<&[u8]>,
        batch: &mut String,
        record: &mut impl FnMut(&str),
        send: &mut impl FnMut(Value) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut started = self.body;
        let mut emit = |text: &str| {
            record(text);
            if !started {
                started = !text.trim().is_empty();
                return send(json!({"text":text}));
            }
            if batch.len() + text.len() > MAX_BATCH_BYTES {
                flush_text(batch, send)?;
            }
            if text.len() >= MAX_BATCH_BYTES {
                return send(json!({"text":text}));
            }
            batch.push_str(text);
            Ok(())
        };
        let parsed = match part {
            Some(bytes) => self.push(bytes, &mut emit),
            None => self.end(&mut emit),
        };
        // A malformed event can follow valid text in this same read.
        flush_text(batch, send)?;
        parsed
    }
}

fn flush_text(
    batch: &mut String,
    send: &mut impl FnMut(Value) -> Result<(), String>,
) -> Result<(), String> {
    if !batch.is_empty() {
        let event = json!({"text":batch.as_str()});
        batch.clear();
        send(event)?;
    }
    Ok(())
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
    if let Some(origin) = url.strip_suffix("/chat/completions").and_then(warm_url) {
        LAST_USE.lock().unwrap().insert(origin, Instant::now());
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
    let mut batch = String::new();
    let mut record = |s: &str| {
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
    };
    // Some compatible services send finish_reason without [DONE] and keep
    // the socket open. Give usage a bounded grace period after the final token.
    let mut trailer_deadline = None;
    loop {
        let deadline = trailer_deadline
            .unwrap_or_else(|| tokio::time::Instant::now() + Duration::from_secs(90));
        let part = match tokio::time::timeout_at(deadline, bytes.next()).await {
            Ok(Some(Ok(part))) => part,
            Ok(None) => break,
            _ if state.finish.is_some() => break,
            Err(_) => return Err("响应超时".into()),
            Ok(Some(Err(_))) => return Err("网络连接中断".into()),
        };
        state.deliver(Some(&part), &mut batch, &mut record, &mut send)?;
        if state.complete {
            break;
        }
        if state.finish.is_some() && trailer_deadline.is_none() {
            trailer_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(300));
        }
    }
    state.deliver(None, &mut batch, &mut record, &mut send)?;
    if state.complete {
        // Drain the remaining HTTP frames for connection reuse off the UI path.
        tokio::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_millis(250), async {
                while let Some(Ok(_)) = bytes.next().await {}
            })
            .await;
        });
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
    let label = window.label();
    let result = run_active(label, &id, async {
        let base = url
            .strip_suffix("/chat/completions")
            .ok_or("请求地址无效")?;
        let key =
            crate::profiles::key_for(label, &provider_id, base, api_key, prompt["model"].as_str())
                .await?;
        stream_chat(url, key, prompt, |event| {
            on_event.send(event).map_err(|_| "窗口已关闭".to_owned())
        })
        .await
    })
    .await;
    let end = match result {
        Ok(metrics) => json!({"metrics":metrics}),
        Err(error) => json!({"error":error}),
    };
    on_event.send(end).map_err(|_| "窗口已关闭".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn cancellation_wins_over_a_late_credential() {
        let (key, read) = oneshot::channel();
        let job = run_active("test-cancel", "old", async {
            read.await.unwrap();
            Ok("transport started")
        });
        tokio::pin!(job);
        tokio::select! {
            biased;
            _ = &mut job => panic!("must wait for credential"),
            _ = std::future::ready(()) => {}
        }
        cancel_if_current("test-cancel", "old");
        key.send(()).unwrap();
        assert_eq!(job.await.unwrap_err(), "请求已取消");
    }

    #[tokio::test]
    async fn previous_request_completion_cannot_cancel_the_replacement() {
        let label = "test-replace";
        let old = run_active::<()>(label, "a", std::future::pending());
        tokio::pin!(old);
        tokio::select! {
            biased;
            _ = &mut old => panic!("old request should still be pending"),
            _ = std::future::ready(()) => {}
        }
        let new = run_active(label, "b", async {
            assert_eq!(old.await.unwrap_err(), "请求已取消");
            cancel_if_current(label, "a");
            tokio::task::yield_now().await;
            Ok("new")
        });
        assert_eq!(new.await.unwrap(), "new");
        assert!(!ACTIVE.lock().unwrap().contains_key(label));
    }

    #[test]
    fn warm_only_exact_hosts_and_throttle_separately() {
        for base in [
            "http://api.deepseek.com",
            "https://api.deepseek.com.example",
            "https://custom.example/v1",
            "https://openrouter.ai/api/v1?x=1",
        ] {
            assert_eq!(warm_url(base), None);
        }
        let first = warm_url(crate::profiles::DEEP).unwrap();
        let second = warm_url(crate::config::ORIGIN).unwrap();
        assert_eq!(warm_url("https://api.deepseek.com/v1"), Some(first));
        let mut times = WarmTimes::new();
        let now = Instant::now();
        assert!(reserve_warm(&mut times, first, now));
        assert!(!reserve_warm(
            &mut times,
            first,
            now + Duration::from_secs(64)
        ));
        assert!(reserve_warm(&mut times, second, now));
        assert!(reserve_warm(
            &mut times,
            first,
            now + Duration::from_secs(65)
        ));
    }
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

    fn delta(text: &str) -> String {
        let event = json!({"choices":[{"delta":{"content":text}}]});
        format!("data: {event}\n\n")
    }

    // Tag each channel send with the number of raw deltas measured so far.
    fn replay(reads: &[String]) -> (Vec<(usize, String)>, Result<(), String>) {
        let mut stream = Stream::default();
        let mut batch = String::new();
        let count = std::cell::Cell::new(0);
        let mut events = Vec::new();
        for part in reads.iter().map(|s| Some(s.as_bytes())).chain([None]) {
            let result = stream.deliver(
                part,
                &mut batch,
                &mut |_| count.set(count.get() + 1),
                &mut |v| {
                    events.push((count.get(), v["text"].as_str().unwrap().to_owned()));
                    Ok(())
                },
            );
            assert!(batch.is_empty());
            if result.is_err() {
                return (events, result);
            }
        }
        (events, Ok(()))
    }

    #[test]
    fn replay_keeps_first_delta_immediate_and_batches_only_one_read() {
        const N: usize = 96;
        let text = "中🍵 ";
        for (per_read, expected_sends) in [(1, 96), (8, 13), (32, 4)] {
            let mut reads = vec![delta(text).repeat(per_read); N / per_read];
            reads.last_mut().unwrap().push_str("data: [DONE]\n\n");
            let (events, result) = replay(&reads);
            result.unwrap();
            assert_eq!(events.len(), expected_sends);
            assert_eq!(events[0], (1, text.to_owned()));
            assert_eq!(events.last().unwrap().0, N);
            let mut answer = String::new();
            for (observed, packet) in events {
                answer.push_str(&packet);
                assert_eq!(answer.len(), observed * text.len());
                assert!(observed == 1 || observed % per_read == 0);
            }
            assert_eq!(answer, text.repeat(N));
        }
    }

    #[test]
    fn replay_keeps_valid_text_before_an_error_and_at_eof() {
        let prefix = delta(" ") + &delta("首") + &delta("次") + &delta("末");
        let (events, result) = replay(&[prefix + "data: {bad}\n\n"]);
        assert!(result.is_err());
        assert_eq!(
            events,
            [(1, " ".into()), (2, "首".into()), (4, "次末".into())]
        );

        let tail = r#"data: {"choices":[{"delta":{"content":"尾"},"finish_reason":"stop"}]}"#;
        let (events, result) = replay(&[delta("头") + tail]);
        result.unwrap();
        assert_eq!(events, [(1, "头".into()), (2, "尾".into())]);
    }

    #[test]
    fn replay_bounds_batches_without_splitting_utf8_or_large_deltas() {
        let small = "x".repeat(MAX_BATCH_BYTES - 1);
        let large = "y".repeat(MAX_BATCH_BYTES + 1);
        let read = delta("首")
            + &delta(&small)
            + &delta("🍵")
            + &delta(&large)
            + &delta("末")
            + "data: [DONE]\n\n";
        let (events, result) = replay(&[read]);
        result.unwrap();
        assert_eq!(
            events,
            [
                (1, "首".into()),
                (3, small),
                (4, "🍵".into()),
                (4, large),
                (5, "末".into())
            ]
        );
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
