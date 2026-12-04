//! Resolve framework literals through the Language Server Protocol.

mod navigation;
mod php_names;
mod project_model;
mod test_target;
use navigation::{Framework, Project};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use url::Url;

fn read<R: BufRead>(input: &mut R) -> io::Result<Option<Value>> {
    let mut size = None;
    let mut bytes = 0;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        bytes += line.len();
        if bytes > 8192 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("Content-Length")
        {
            size = value.trim().parse::<usize>().ok();
        }
    }
    let size = size
        .filter(|size| *size <= 12 * 1024 * 1024)
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut body = vec![0; size];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

fn path(uri: &Value) -> Option<std::path::PathBuf> {
    Url::parse(uri.as_str()?).ok()?.to_file_path().ok()
}

fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--test-target") {
        return test_target::run();
    }
    if std::env::args().nth(1).as_deref() == Some("--dependency-source") {
        return project_model::open_archive();
    }
    if std::env::args().nth(1).as_deref() == Some("--dependency-command") {
        return project_model::management::run();
    }
    if std::env::args().nth(1).as_deref() == Some("--project-model") {
        return project_model::run();
    }
    let framework = match std::env::args().nth(1).as_deref() {
        Some("less") => Framework::Less,
        Some("styles") => Framework::Styles,
        Some("nuxt") => Framework::Nuxt,
        Some("sveltekit") => Framework::SvelteKit,
        Some("react") => Framework::React,
        Some("next") => Framework::Next,
        Some("django") => Framework::Django,
        Some("symfony") => Framework::Symfony,
        Some("laravel") => Framework::Laravel,
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    let mut project = None;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while let Some(message) = read(&mut input)? {
        let params = &message["params"];
        let document = &params["textDocument"];
        let result = match message["method"].as_str() {
            Some("initialize") => {
                project = path(&params["rootUri"]).and_then(|root| Project::new(framework, root));
                json!({"capabilities":{"textDocumentSync":1,"definitionProvider":framework!=Framework::React,"codeActionProvider":framework==Framework::React,"referencesProvider":framework==Framework::Styles,"positionEncoding":"utf-16"}})
            }
            Some("textDocument/didOpen" | "textDocument/didChange") => {
                if let (Some(project), Some(path), Some(text)) = (
                    project.as_mut(),
                    path(&document["uri"]),
                    document["text"].as_str().or_else(|| {
                        params
                            .pointer("/contentChanges/0/text")
                            .and_then(Value::as_str)
                    }),
                ) {
                    project.update(path, text);
                }
                continue;
            }
            Some("textDocument/didClose") => {
                if let (Some(project), Some(path)) = (project.as_mut(), path(&document["uri"])) {
                    project.close(&path);
                }
                continue;
            }
            Some(method @ ("textDocument/definition" | "textDocument/references")) => {
                let targets = path(&document["uri"])
                    .and_then(|path| {
                        let project = project.as_ref()?;
                        let line = params
                            .pointer("/position/line")?
                            .as_u64()?
                            .try_into()
                            .ok()?;
                        let column = params
                            .pointer("/position/character")?
                            .as_u64()?
                            .try_into()
                            .ok()?;
                        if method == "textDocument/references" {
                            project.references(
                                &path,
                                line,
                                column,
                                params["context"]["includeDeclaration"]
                                    .as_bool()
                                    .unwrap_or(false),
                            )
                        } else {
                            project.definitions(&path, line, column)
                        }
                    })
                    .unwrap_or_default();
                json!(targets)
            }
            Some("textDocument/codeAction") if framework == Framework::React => {
                let action = project
                    .as_ref()
                    .and_then(|project| project.react_action(params));
                json!(action.into_iter().collect::<Vec<_>>())
            }
            Some("exit") => break,
            Some("shutdown") => Value::Null,
            _ if message.get("id").is_some() => {
                reply(
                    &mut output,
                    json!({"jsonrpc":"2.0","id":message["id"],"error":{"code":-32601,"message":"Method not found"}}),
                )?;
                continue;
            }
            _ => continue,
        };
        if let Some(id) = message.get("id") {
            reply(
                &mut output,
                json!({"jsonrpc":"2.0","id":id,"result":result}),
            )?;
        }
    }
    Ok(())
}

fn reply(output: &mut impl Write, message: Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(&message)?;
    write!(output, "Content-Length: {}\r\n\r\n", bytes.len())?;
    output.write_all(&bytes)?;
    output.flush()
}
