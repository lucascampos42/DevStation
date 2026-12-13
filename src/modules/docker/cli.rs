//! Docker pelo CLI: um `docker ... --format '{{json .}}'` por lista, sem
//! runtime async nem biblioteca extra.

use serde_json::Value;

use super::{Action, Container, Image, Volume};
use crate::proc;

/// (id, cpu %, memória usada, limite de memória)
type Stats = (String, Option<f32>, Option<u64>, Option<u64>);

pub(crate) fn collect() -> anyhow::Result<(Vec<Container>, Vec<Image>, Vec<Volume>)> {
    let mut containers = containers()?;
    if let Ok(stats) = stats() {
        for container in &mut containers {
            if let Some((cpu, used, limit)) = stats
                .iter()
                .find(|(id, ..)| id.starts_with(&container.id))
                .map(|(_, cpu, used, limit)| (*cpu, *used, *limit))
            {
                container.cpu = cpu;
                container.mem_used = used;
                container.mem_limit = limit;
            }
        }
    }
    Ok((containers, images()?, volumes()?))
}

fn list(args: &[&str]) -> anyhow::Result<Vec<Value>> {
    let raw = proc::run("docker", args)?;
    Ok(raw
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect())
}

fn containers() -> anyhow::Result<Vec<Container>> {
    Ok(list(&["ps", "-a", "--no-trunc", "--format", "{{json .}}"])?
        .iter()
        .filter_map(parse_container)
        .collect())
}

fn images() -> anyhow::Result<Vec<Image>> {
    Ok(list(&["images", "--no-trunc", "--format", "{{json .}}"])?
        .iter()
        .filter_map(parse_image)
        .collect())
}

fn volumes() -> anyhow::Result<Vec<Volume>> {
    Ok(list(&["volume", "ls", "--format", "{{json .}}"])?
        .iter()
        .filter_map(parse_volume)
        .collect())
}

fn stats() -> anyhow::Result<Vec<Stats>> {
    Ok(list(&["stats", "--no-stream", "--format", "{{json .}}"])?
        .iter()
        .filter_map(parse_stats)
        .collect())
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

pub(crate) fn parse_container(value: &Value) -> Option<Container> {
    let id = text(value, "ID");
    if id.is_empty() {
        return None;
    }
    Some(Container {
        id: id.chars().take(12).collect(),
        name: text(value, "Names"),
        image: text(value, "Image"),
        state: text(value, "State"),
        status: text(value, "Status"),
        ports: text(value, "Ports"),
        cpu: None,
        mem_used: None,
        mem_limit: None,
    })
}

pub(crate) fn parse_image(value: &Value) -> Option<Image> {
    let id = text(value, "ID");
    if id.is_empty() {
        return None;
    }
    Some(Image {
        id: id.trim_start_matches("sha256:").chars().take(12).collect(),
        repository: text(value, "Repository"),
        tag: text(value, "Tag"),
        size: text(value, "Size"),
        created: text(value, "CreatedSince"),
    })
}

pub(crate) fn parse_volume(value: &Value) -> Option<Volume> {
    let name = text(value, "Name");
    if name.is_empty() {
        return None;
    }
    Some(Volume {
        name,
        driver: text(value, "Driver"),
        mountpoint: text(value, "Mountpoint"),
    })
}

#[allow(clippy::type_complexity)]
pub(crate) fn parse_stats(
    value: &Value,
) -> Option<(String, Option<f32>, Option<u64>, Option<u64>)> {
    let id = text(value, "ID");
    if id.is_empty() {
        return None;
    }
    let cpu = text(value, "CPUPerc")
        .trim_end_matches('%')
        .parse::<f32>()
        .ok();
    let usage = text(value, "MemUsage");
    let (used, limit) = usage.split_once('/').map_or((None, None), |(used, limit)| {
        (parse_size(used.trim()), parse_size(limit.trim()))
    });
    Some((id, cpu, used, limit))
}

/// "12.3MiB", "1.5GiB", "0B" -> bytes.
pub(crate) fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let number: f64 = number.replace(',', ".").parse().ok()?;
    let unit = unit.trim().to_ascii_lowercase();
    let factor = match unit.as_str() {
        "" | "b" => 1.0,
        "kb" | "kib" => 1024.0,
        "mb" | "mib" => 1024.0 * 1024.0,
        "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((number * factor) as u64)
}

pub(crate) fn act(action: &Action) -> anyhow::Result<String> {
    let out = match action {
        Action::Start(id) => proc::run("docker", &["start", id])?,
        Action::Stop(id) => proc::run("docker", &["stop", id])?,
        Action::Restart(id) => proc::run("docker", &["restart", id])?,
        Action::RemoveContainer(id) => proc::run("docker", &["rm", id])?,
        Action::RemoveImage(id) => proc::run("docker", &["rmi", id])?,
        Action::RemoveVolume(name) => proc::run("docker", &["volume", "rm", name])?,
        Action::PruneImages => proc::run("docker", &["image", "prune", "-f"])?,
        Action::PruneVolumes => proc::run("docker", &["volume", "prune", "-f"])?,
    };
    Ok(out.trim().to_string())
}

pub(crate) fn logs(id: &str) -> anyhow::Result<String> {
    proc::run_combined("docker", &["logs", "--tail", "300", "--timestamps", id])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size("0B"), Some(0));
        assert_eq!(parse_size("2KiB"), Some(2048));
        assert_eq!(parse_size("1.5MiB"), Some(1_572_864));
        assert_eq!(parse_size("1,5GiB"), Some(1_610_612_736));
        assert_eq!(parse_size("muitos"), None);
    }

    #[test]
    fn image_id_drops_the_digest_prefix() {
        let image = |tag: &str| {
            parse_image(&serde_json::json!({
                "ID": "sha256:18a702e15a99c20797ec", "Repository": "web", "Tag": tag
            }))
            .unwrap()
        };
        assert_eq!(image("latest").id, "18a702e15a99");
        assert_eq!(image("latest").reference(), "web:latest");
        assert_eq!(image("<none>").reference(), "18a702e15a99");
    }

    #[test]
    fn parses_container_and_stats() {
        let line = r#"{"ID":"7232c0ae39ba0000","Names":"web","Image":"nginx:alpine","State":"running","Status":"Up 2 hours","Ports":"0.0.0.0:80->80/tcp"}"#;
        let value: Value = serde_json::from_str(line).unwrap();
        let container = parse_container(&value).unwrap();
        assert_eq!(container.id, "7232c0ae39ba");
        assert_eq!(container.name, "web");
        assert_eq!(container.state, "running");

        let stats: Value = serde_json::from_str(
            r#"{"ID":"7232c0ae39ba","CPUPerc":"12.50%","MemUsage":"1.5GiB / 8GiB"}"#,
        )
        .unwrap();
        let (id, cpu, used, limit) = parse_stats(&stats).unwrap();
        assert_eq!(id, "7232c0ae39ba");
        assert_eq!(cpu, Some(12.5));
        assert_eq!(used, Some(1_610_612_736));
        assert_eq!(limit, Some(8 * 1024 * 1024 * 1024));
    }
}
