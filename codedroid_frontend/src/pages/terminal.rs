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

    let send_raw = move |seq: String| {
        if let Some(sid) = session_id.get_untracked() {
            let sid = sid.clone();
            spawn_local(async move {
                let _ = api::send_terminal_input_api(&sid, &seq).await;
            });
        }
    };

    let on_keydown = {
        let send_raw = send_raw.clone();
        move |e: KeyboardEvent| {
            let key = e.key();
            let mut handled = true;
            let seq = match key.as_str() {
                "Enter" => "\r".to_string(),
                "Backspace" => "\x7f".to_string(),
                "Tab" => "\t".to_string(),
                "Escape" => "\x1b".to_string(),
                "ArrowUp" => "\x1b[A".to_string(),
                "ArrowDown" => "\x1b[B".to_string(),
                "ArrowLeft" => "\x1b[D".to_string(),
                "ArrowRight" => "\x1b[C".to_string(),
                "c" if e.ctrl_key() => "\x03".to_string(),
                "d" if e.ctrl_key() => "\x04".to_string(),
                "z" if e.ctrl_key() => "\x1a".to_string(),
                _ => {
                    handled = false;
                    "".to_string()
                }
            };
            if handled {
                e.prevent_default();
                send_raw(seq);
            }
        }
    };

    let on_input_fn = {
        let send_raw = send_raw.clone();
        let input = input.clone();
        move |e: web_sys::Event| {
            let val = event_target_value(&e);
            if !val.is_empty() {
                send_raw(val);
                input.set(String::new());
            }
        }
    };

    let input_ref = NodeRef::<leptos::html::Input>::new();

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

            <div class="terminal-output" on:click=move |_| {
                if let Some(inp) = input_ref.get() {
                    let _ = inp.focus();
                }
            }>
                <pre class="terminal-pre">{move || render_ansi(&output.get())}</pre>
            </div>

            <div class=move || if is_running.get() { "terminal-input-row terminal-input-hidden" } else { "terminal-input-row" }>
                {move || {
                    if !is_running.get() {
                        view! { <span class="terminal-prompt">"$"</span> }.into_any()
                    } else {
                        view! {}.into_any()
                    }
                }}
                <input
                    type="text"
                    class="terminal-input"
                    node_ref=input_ref
                    prop:value=move || input.get()
                    on:input=on_input_fn
                    on:keydown=on_keydown
                    autofocus=true
                    placeholder=move || if is_running.get() { "Type to input to terminal..." } else { "Type a command..." }
                />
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
                    Ok((text, alive, running)) => {
                        is_running.set(running);
                        if !text.is_empty() {
                            output.update(|o| {
                                o.push_str(&text);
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



fn render_ansi(input: &str) -> String {
    let mut lines: Vec<String> = vec![String::new()];
    let mut cursor_x = 0;
    let mut cursor_y = 0;

    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                cursor_x = 0;
            }
            '\n' => {
                cursor_y += 1;
                if cursor_y >= lines.len() {
                    lines.push(String::new());
                }
                cursor_x = 0;
            }
            '\u{07}' => {} // Bell - ignore
            '\u{08}' => { // Backspace
                if cursor_x > 0 {
                    cursor_x -= 1;
                }
            }
            '\u{1b}' => {
                if let Some(&'[') = chars.peek() {
                    let _ = chars.next(); // consume '['
                    
                    let mut params = String::new();
                    while let Some(&next_c) = chars.peek() {
                        if next_c.is_digit(10) || next_c == ';' || next_c == '?' {
                            params.push(chars.next().unwrap());
                        } else {
                            break;
                        }
                    }
                    
                    if let Some(cmd) = chars.next() {
                        match cmd {
                            'A' => {
                                let n = params.parse::<usize>().unwrap_or(1);
                                if cursor_y >= n {
                                    cursor_y -= n;
                                } else {
                                    cursor_y = 0;
                                }
                            }
                            'B' => {
                                let n = params.parse::<usize>().unwrap_or(1);
                                cursor_y += n;
                                while cursor_y >= lines.len() {
                                    lines.push(String::new());
                                }
                            }
                            'C' => {
                                let n = params.parse::<usize>().unwrap_or(1);
                                cursor_x += n;
                                let line = &mut lines[cursor_y];
                                let char_len = line.chars().count();
                                if cursor_x > char_len {
                                    line.push_str(&" ".repeat(cursor_x - char_len));
                                }
                            }
                            'D' => {
                                let n = params.parse::<usize>().unwrap_or(1);
                                if cursor_x >= n {
                                    cursor_x -= n;
                                } else {
                                    cursor_x = 0;
                                }
                            }
                            'H' | 'f' => {
                                let parts: Vec<&str> = params.split(';').collect();
                                let row = parts.get(0).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
                                let col = parts.get(1).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
                                
                                cursor_y = if row > 0 { row - 1 } else { 0 };
                                cursor_x = if col > 0 { col - 1 } else { 0 };
                                
                                while cursor_y >= lines.len() {
                                    lines.push(String::new());
                                }
                            }
                            'J' => {
                                let mode = params.parse::<usize>().unwrap_or(0);
                                if mode == 2 {
                                    lines.clear();
                                    lines.push(String::new());
                                    cursor_x = 0;
                                    cursor_y = 0;
                                } else if mode == 0 {
                                    if cursor_y < lines.len() {
                                        lines.truncate(cursor_y + 1);
                                        if let Some(line) = lines.get_mut(cursor_y) {
                                            let char_len = line.chars().count();
                                            if cursor_x < char_len {
                                                let truncated: String = line.chars().take(cursor_x).collect();
                                                *line = truncated;
                                            }
                                        }
                                    }
                                }
                            }
                            'K' => {
                                let mode = params.parse::<usize>().unwrap_or(0);
                                if cursor_y < lines.len() {
                                    let line = &mut lines[cursor_y];
                                    let char_len = line.chars().count();
                                    if mode == 0 {
                                        if cursor_x < char_len {
                                            let truncated: String = line.chars().take(cursor_x).collect();
                                            *line = truncated;
                                        }
                                    } else if mode == 1 {
                                        if cursor_x < char_len {
                                            let rest: String = line.chars().skip(cursor_x).collect();
                                            *line = " ".repeat(cursor_x) + &rest;
                                        } else {
                                            *line = " ".repeat(cursor_x);
                                        }
                                    } else if mode == 2 {
                                        line.clear();
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                } else if let Some(cmd) = chars.peek() {
                    let c_val = *cmd;
                    if c_val == '(' || c_val == ')' {
                        let _ = chars.next();
                        let _ = chars.next();
                    } else if (0x40..=0x5F).contains(&(c_val as u32)) {
                        let _ = chars.next();
                    }
                }
            }
            c_char => {
                while cursor_y >= lines.len() {
                    lines.push(String::new());
                }
                let line = &mut lines[cursor_y];
                let char_len = line.chars().count();
                if cursor_x > char_len {
                    line.push_str(&" ".repeat(cursor_x - char_len));
                }
                
                if cursor_x == char_len {
                    line.push(c_char);
                } else {
                    let mut new_line = String::with_capacity(line.len());
                    let mut char_count = 0;
                    let mut inserted = false;
                    for old_c in line.chars() {
                        if char_count == cursor_x {
                            new_line.push(c_char);
                            inserted = true;
                        } else {
                            new_line.push(old_c);
                        }
                        char_count += 1;
                    }
                    if !inserted {
                        new_line.push(c_char);
                    }
                    *line = new_line;
                }
                cursor_x += 1;
            }
        }
    }
    
    while lines.len() > 1 && lines.last().map(|s| s.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    
    lines.join("\n")
}
