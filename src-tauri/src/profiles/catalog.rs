use super::model::{valid_model_id, MAX_MODELS};
use crate::http::CLIENT;
use serde_json::{json, Value};
use std::time::Duration;

const MAX_BYTES: usize = 16 * 1024 * 1024;

pub(super) async fn fetch(base: &str, key: String) -> Result<Vec<Value>, String> {
    let mut r = CLIENT
        .get(format!("{base}/models"))
        .timeout(Duration::from_secs(14));
    if !key.is_empty() {
        r = r.bearer_auth(key)
    }
    let mut res = r.send().await.map_err(|_| "获取失败，请检查网络和地址")?;
    if !res.status().is_success() {
        return Err(format!(
            "HTTP {}，可检查密钥或手动添加模型",
            res.status().as_u16()
        ));
    }
    let mut data = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| "读取模型列表失败")? {
        if data.len() + chunk.len() > MAX_BYTES {
            return Err("模型列表过大，请手动添加".into());
        }
        data.extend_from_slice(&chunk);
    }

    parse(&data)
}

fn parse(data: &[u8]) -> Result<Vec<Value>, String> {
    let v: Value = serde_json::from_slice(data).map_err(|_| "平台未返回有效的模型列表")?;
    let rows = v["data"]
        .as_array()
        .or_else(|| v.as_array())
        .ok_or("请用模型 ID 手动添加")?;
    let mut out = vec![];
    for row in rows.iter().take(MAX_MODELS) {
        let Some(mid) = row["id"].as_str().or_else(|| row.as_str()) else {
            continue;
        };
        if !valid_model_id(mid) {
            continue;
        }
        if let Some(modes) = row["architecture"]["output_modalities"].as_array() {
            if !modes.iter().any(|x| x == "text") {
                continue;
            }
        }
        let name = row["name"]
            .as_str()
            .unwrap_or(mid)
            .chars()
            .filter(|c| !c.is_control())
            .take(150)
            .collect::<String>();
        let mut item =
            json!({"id":mid,"name":name,"reasoning":row["reasoning"],"effort":row["effort"]});
        if let Some(inputs) = row["architecture"]["input_modalities"]
            .as_array()
            .or_else(|| row["input_modalities"].as_array())
        {
            item["input_modalities"] = json!(inputs);
        }
        out.push(item);
    }
    if out.is_empty() {
        return Err("没有可用对话模型，可以手动输入 ID".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_catalog_formats_keep_text_models_and_reasoning_metadata() {
        let rows = json!([
            "a", "bad id", null,
            {"id":"image","architecture":{"output_modalities":["image"]}},
            {"id":"b","name":"B\neta","architecture":{"output_modalities":["text","image"]},
             "reasoning":{"mandatory":true},"effort":{"supported_levels":["low"]}}
        ]);
        let expected = json!([
            {"id":"a","name":"a","reasoning":null,"effort":null},
            {"id":"b","name":"Beta","reasoning":{"mandatory":true},"effort":{"supported_levels":["low"]}}
        ]);
        for response in [json!({"data":rows}), rows] {
            assert_eq!(
                Value::Array(parse(&serde_json::to_vec(&response).unwrap()).unwrap()),
                expected
            );
        }
    }

    #[test]
    fn normalizes_input_modalities_separately_from_output_support() {
        let rows = parse(
            br#"[
                {"id":"a","architecture":{"input_modalities":["image","text"],"output_modalities":["text"]}},
                {"id":"b","input_modalities":["text"],"architecture":{"output_modalities":["image","text"]}},
                {"id":"c","architecture":{"output_modalities":["text","image"]}}
            ]"#,
        )
        .unwrap();
        assert_eq!(rows[0]["input_modalities"], json!(["image", "text"]));
        assert_eq!(rows[1]["input_modalities"], json!(["text"]));
        assert!(rows[2].get("input_modalities").is_none());
    }

    #[test]
    fn unusable_model_lists_return_errors_instead_of_an_empty_catalog() {
        for bad in [
            "not json",
            "{}",
            r#"{"data": null}"#,
            r#"["", "bad id", {"id":12}]"#,
        ] {
            assert!(parse(bad.as_bytes()).is_err());
        }
    }
}
