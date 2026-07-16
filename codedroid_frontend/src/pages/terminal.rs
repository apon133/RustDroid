use crate::api;
use crate::components::app_bar::AppBar;
use crate::components::icon::LucideIcon;
use crate::store;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_router::hooks::use_params_map;
use web_sys::KeyboardEvent;

#[component]
pub fn TerminalPage() -> impl IntoView {
    let params = use_params_map();
    let project_path = RwSignal::new(String::new());
    let output = RwSignal::new(String::from("Connecting to CodeDroid environment...\n"));
    let input = RwSignal::new(String::new());
    let session_id = RwSignal::new(None::<String>);
    let is_running = RwSignal::new(false);
    let history = RwSignal::new(Vec::<String>::new());
    let history_idx = RwSignal::new(-1i32);

    // Resolve project path from :id param or first project.
    {
        let project_path = project_path.clone();
        let id = params.get_untracked().get("id").unwrap_or_default();
        let projects = store::load_projects();
        let path = if id.is_empty() {
            projects.first().map(|p| p.path.clone()).unwrap_or_default()
        } else {
            projects.into_iter().find(|p| p.id == id).map(|p| p.path).unwrap_or_default()
        };
        project_path.set(path);
    }

    let start_session = {
        let project_path = project_path.clone();
        let output = output.clone();
        let session_id = session_id.clone();
        let is_running = is_running.clone();
        move || {
            let project_path = project_path.get_untracked();
            let output = output.clone();
            let session_id = session_id.clone();
            let is_running = is_running.clone();
            spawn_local(async move {
                output.update(|o| o.push_str("\n[Starting session...]\n"));
                match api::start_terminal_api(&project_path).await {
                    Ok(sid) => {
                        session_id.set(Some(sid.clone()));
                        is_running.set(true);
                        poll_loop(sid, output.clone(), is_running.clone());
                    }
                    Err(e) => output.update(|o| o.push_str(&format!("\n[Failed to start: {}]\n", e))),
                }
            });
        }
    };

    start_session();

    let send_input = {
        let session_id = session_id.clone();
        let input = input.clone();
        let output = output.clone();
        let history = history.clone();
        let history_idx = history_idx.clone();
        move || {
            let text = input.get_untracked();
            let trimmed = text.trim().to_string();
            if let Some(sid) = session_id.get_untracked() {
                let sid = sid.clone();
                let output = output.clone();
                let text_clone = text.clone();
                if trimmed == "clear" {
                    output.set(String::new());
                }
                spawn_local(async move {
                    let _ = api::send_terminal_input_api(&sid, &format!("{}\n", text_clone)).await;
                });
                if !trimmed.is_empty() {
                    history.update(|h| h.push(text.clone()));
                    history_idx.set(-1);
                }
                input.set(String::new());
            }
        }
    };

    let send_raw = move |seq: String| {
        if let Some(sid) = session_id.get_untracked() {
            let sid = sid.clone();
            spawn_local(async move {
                let _ = api::send_terminal_input_api(&sid, &seq).await;
            });
        }
    };

    let on_keydown = move |e: KeyboardEvent| {
        match e.key().as_str() {
            "Enter" => { e.prevent_default(); send_input(); }
            "ArrowUp" => {
                let h = history.get_untracked();
                if h.is_empty() { return; }
                let mut idx = history_idx.get_untracked();
                if idx < 0 { idx = h.len() as i32 - 1; } else { idx -= 1; }
                if idx >= 0 {
                    history_idx.set(idx);
                    input.set(h[idx as usize].clone());
                }
            }
            "ArrowDown" => {
                let h = history.get_untracked();
                if h.is_empty() { return; }
                let mut idx = history_idx.get_untracked();
                if idx < 0 { return; }
                idx += 1;
                if idx >= h.len() as i32 {
                    history_idx.set(-1);
                    input.set(String::new());
                } else {
                    history_idx.set(idx);
                    input.set(h[idx as usize].clone());
                }
            }
            _ => {}
        }
    };

    let key_btns = [
        ("ESC", "\x1B".to_string()),
        ("CTRL+C", "\x03".to_string()),
        ("CTRL+D", "\x04".to_string()),
        ("TAB", "\t".to_string()),
        ("pkg update", "".to_string()),
        ("clear", "".to_string()),
    ];

    view! {
        <div class="terminal-page">
            <AppBar title="CodeDroid Terminal".to_string() back=true>
                <button class="btn btn-icon" title="Restart session"
                    on:click=move |_| start_session()>
                    <LucideIcon name="refresh-cw" size="20" />
                </button>
            </AppBar>

            <div class="terminal-status">
                <span class="term-dot" class:alive=move || is_running.get()></span>
                <span>{move || if is_running.get() { "codedroid-session" } else { "disconnected" }}</span>
            </div>

            <div class="terminal-output">
                <pre class="terminal-pre">{move || output.get()}</pre>
            </div>

            <div class="terminal-input-row">
                <span class="terminal-prompt">"$"</span>
                <input
                    type="text"
                    class="terminal-input"
                    prop:value=move || input.get()
                    on:input=move |e: web_sys::Event| input.set(event_target_value(&e))
                    on:keydown=on_keydown
                    autofocus=true
                    placeholder="type a command…"
                />
            </div>

            <div class="terminal-keys">
                {key_btns.into_iter().map(|(label, seq)| {
                    let send_raw = send_raw.clone();
                    let input = input.clone();
                    view! {
                        <button class="term-key"
                            on:click=move |_| {
                                if label == "pkg update" {
                                    input.set("pkg update".to_string());
                                } else if label == "clear" {
                                    send_raw("\x0c".to_string());
                                } else {
                                    send_raw(seq.clone());
                                }
                            }>
                            {label}
                        </button>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}

fn poll_loop(session_id: String, output: RwSignal<String>, is_running: RwSignal<bool>) {
    spawn_local(async move {
        loop {
            if let Some(sid) = session_id.clone().into() {
                let sid = sid.clone();
                match api::poll_terminal_output_api(&sid).await {
                    Ok((text, alive)) => {
                        if !text.is_empty() {
                            output.update(|o| {
                                // strip ANSI escape sequences
                                let cleaned = text.replace('\u{1B}', ""); // ponytail: minimal ANSI strip
                                o.push_str(&cleaned);
                                if o.len() > 20000 { *o = o.split_off(o.len() - 20000); }
                            });
                        }
                        if !alive {
                            is_running.set(false);
                            output.update(|o| o.push_str("\n[Session exited]\n"));
                            break;
                        }
                    }
                    Err(_) => { break; }
                }
            }
            gloo_timers::future::TimeoutFuture::new(300).await;
        }
    });
}
