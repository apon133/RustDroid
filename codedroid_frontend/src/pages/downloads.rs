use crate::api;
use crate::components::app_bar::AppBar;
use crate::components::icon::LucideIcon;
use leptos::prelude::*;
use leptos::task::spawn_local;
use web_sys::Event;

#[derive(Clone, Copy, PartialEq)]
enum LangCategory {
    Language,
    Framework,
    Tool,
}

impl LangCategory {
    fn label(&self) -> &'static str {
        match self {
            LangCategory::Language => "Languages",
            LangCategory::Framework => "Frameworks",
            LangCategory::Tool => "System Tools",
        }
    }
}

#[derive(Clone, Copy)]
struct LangMeta {
    name: &'static str,
    icon: &'static str,
    category: LangCategory,
    // Key understood by the backend's /install_language endpoint. Frameworks
    // that share the Node toolchain map to "javascript"/"typescript".
    backend_key: &'static str,
}

const LANGUAGES: &[LangMeta] = &[
    LangMeta { name: "Rust", icon: "rust", category: LangCategory::Language, backend_key: "rust" },
    LangMeta { name: "Go", icon: "go", category: LangCategory::Language, backend_key: "go" },
    LangMeta { name: "Dart", icon: "dart", category: LangCategory::Language, backend_key: "dart" },
    LangMeta { name: "C", icon: "c", category: LangCategory::Language, backend_key: "c" },
    LangMeta { name: "C++", icon: "cpp", category: LangCategory::Language, backend_key: "cpp" },
    LangMeta { name: "C#", icon: "csharp", category: LangCategory::Language, backend_key: "csharp" },
    LangMeta { name: "Python", icon: "python", category: LangCategory::Language, backend_key: "python" },
    LangMeta { name: "Kotlin", icon: "kotlin", category: LangCategory::Language, backend_key: "kotlin" },
    LangMeta { name: "Swift", icon: "swift", category: LangCategory::Language, backend_key: "swift" },
    LangMeta { name: "Ruby", icon: "ruby", category: LangCategory::Language, backend_key: "ruby" },
    LangMeta { name: "JavaScript", icon: "javascript", category: LangCategory::Language, backend_key: "javascript" },
    LangMeta { name: "TypeScript", icon: "typescript", category: LangCategory::Language, backend_key: "typescript" },
    LangMeta { name: "Vanilla JS", icon: "javascript", category: LangCategory::Framework, backend_key: "javascript" },
    LangMeta { name: "React", icon: "react", category: LangCategory::Framework, backend_key: "javascript" },
    LangMeta { name: "Vue", icon: "vue", category: LangCategory::Framework, backend_key: "javascript" },
    LangMeta { name: "Svelte", icon: "svelte", category: LangCategory::Framework, backend_key: "javascript" },
    LangMeta { name: "Angular", icon: "angular", category: LangCategory::Framework, backend_key: "javascript" },
    LangMeta { name: "Next.js", icon: "nextjs", category: LangCategory::Framework, backend_key: "javascript" },
    LangMeta { name: "Remix", icon: "remix", category: LangCategory::Framework, backend_key: "javascript" },
    LangMeta { name: "Git Version Control", icon: "git", category: LangCategory::Tool, backend_key: "git" },
];

#[component]
pub fn DownloadsPage() -> impl IntoView {
    let tab = RwSignal::new(LangCategory::Language);
    let statuses: RwSignal<std::collections::HashMap<&'static str, bool>> =
        RwSignal::new(std::collections::HashMap::new());
    let busy: RwSignal<std::collections::HashSet<&'static str>> =
        RwSignal::new(std::collections::HashSet::new());
    let logs: RwSignal<std::collections::HashMap<&'static str, String>> =
        RwSignal::new(std::collections::HashMap::new());
    let git_url = RwSignal::new(String::new());
    let git_status = RwSignal::new(String::new());
    let git_logs = RwSignal::new(String::new());
    let git_elapsed = RwSignal::new(0u64);

    let check_all = {
        let statuses = statuses.clone();
        move || {
            let statuses = statuses.clone();
            spawn_local(async move {
                let mut next = std::collections::HashMap::new();
                for lang in LANGUAGES {
                    if let Ok(res) = api::check_language_api(lang.backend_key).await {
                        next.insert(lang.name, res.installed);
                    } else {
                        next.insert(lang.name, false);
                    }
                }
                statuses.set(next);
            });
        }
    };

    // Initial status check
    check_all();

    let install = {
        let statuses = statuses.clone();
        let busy = busy.clone();
        let logs = logs.clone();
        move |name: &'static str| {
            let statuses = statuses.clone();
            let busy = busy.clone();
            let logs = logs.clone();
            let key = LANGUAGES.iter().find(|l| l.name == name).map(|l| l.backend_key).unwrap_or(name);
            spawn_local(async move {
                busy.update(|b| { b.insert(name); });
                logs.update(|l| { l.insert(name, "Initializing installation...\n".to_string()); });
                match api::install_language_api(key).await {
                    Ok(res) => {
                        logs.update(|l| {
                            l.insert(name, format!("{}\n{}", l.get(&name).unwrap_or(&String::new()), res.message));
                        });
                        if !res.success {
                            logs.update(|l| { l.insert(name, format!("{}\n{}", l.get(&name).unwrap_or(&String::new()), res.output)); });
                        }
                        statuses.update(|s| { s.insert(name, res.success); });
                    }
                    Err(e) => {
                        logs.update(|l| {
                            l.insert(name, format!("{}\nERROR: {}", l.get(&name).unwrap_or(&String::new()), e));
                        });
                    }
                }
                busy.update(|b| { b.remove(&name); });
            });
        }
    };

    let cancel = {
        let busy = busy.clone();
        let logs = logs.clone();
        move |name: &'static str| {
            let busy = busy.clone();
            let logs = logs.clone();
            spawn_local(async move {
                busy.update(|b| { b.remove(&name); });
                logs.update(|l| {
                    l.insert(name, format!("{}\nCancelling installation...\n", l.get(&name).unwrap_or(&String::new())));
                });
                match api::cancel_installation_api().await {
                    Ok(res) => {
                        logs.update(|l| {
                            l.insert(name, format!("{}\n{}", l.get(&name).unwrap_or(&String::new()), res.message));
                        });
                    }
                    Err(e) => {
                        logs.update(|l| {
                            l.insert(name, format!("{}\nError cancelling: {}", l.get(&name).unwrap_or(&String::new()), e));
                        });
                    }
                }
            });
        }
    };

    let delete = {
        let statuses = statuses.clone();
        let busy = busy.clone();
        let logs = logs.clone();
        move |name: &'static str, backend_key: &'static str| {
            let statuses = statuses.clone();
            let busy = busy.clone();
            let logs = logs.clone();
            spawn_local(async move {
                busy.update(|b| { b.insert(name); });
                logs.update(|l| {
                    l.insert(name, "Deleting/Uninstalling SDK...\n".to_string());
                });
                match api::delete_language_api(backend_key).await {
                    Ok(res) => {
                        logs.update(|l| {
                            l.insert(name, format!("{}\n{}", l.get(&name).unwrap_or(&String::new()), res.message));
                        });
                        if let Ok(check_res) = api::check_language_api(backend_key).await {
                            statuses.update(|s| { s.insert(name, check_res.installed); });
                        } else {
                            statuses.update(|s| { s.insert(name, false); });
                        }
                    }
                    Err(e) => {
                        logs.update(|l| {
                            l.insert(name, format!("{}\nError deleting: {}", l.get(&name).unwrap_or(&String::new()), e));
                        });
                    }
                }
                busy.update(|b| { b.remove(&name); });
            });
        }
    };

    let clone_git = {
        let git_url = git_url.clone();
        let git_status = git_status.clone();
        let git_logs = git_logs.clone();
        let git_elapsed = git_elapsed.clone();
        move |_| {
            let url = git_url.get_untracked().trim().to_string();
            if url.is_empty() { return; }
            let git_status = git_status.clone();
            let git_logs = git_logs.clone();
            let git_elapsed = git_elapsed.clone();
            spawn_local(async move {
                git_status.set("Cloning".to_string());
                git_elapsed.set(0);
                let start = web_sys::js_sys::Date::now();
                let interval = gloo_timers::callback::Interval::new(1000, move || {
                    if git_status.get_untracked() == "Cloning" {
                        git_elapsed.set(((web_sys::js_sys::Date::now() - start) / 1000.0) as u64);
                    }
                });
                let handle = interval.forget();
                let repo_name = url.split('/').last().unwrap_or("repo").replace(".git", "");
                match api::git_clone_api(&url, &repo_name, "").await {
                    Ok(res) => {
                        git_status.set(if res.success { "Success".to_string() } else { "Failed".to_string() });
                        git_logs.update(|l| l.push_str(&format!("{}\n", res.output)));
                        if !res.success { git_logs.update(|l| l.push_str(&format!("ERROR: {}\n", res.error.unwrap_or_default()))); }
                    }
                    Err(e) => {
                        git_status.set("Failed".to_string());
                        git_logs.update(|l| l.push_str(&format!("ERROR: {}\n", e)));
                    }
                }
                drop(handle);
            });
        }
    };

    let tab_view = move |cat: LangCategory| {
        let items: Vec<&LangMeta> = LANGUAGES.iter().filter(|l| l.category == cat).collect();
        let statuses = statuses.clone();
        let busy = busy.clone();
        let logs = logs.clone();
        let install = install.clone();
        let cancel = cancel.clone();
        let delete = delete.clone();
        view! {
            <div class="pkg-list">
                {items.into_iter().map(|lang| {
                    let statuses = statuses.clone();
                    let busy = busy.clone();
                    let logs = logs.clone();
                    let install = install.clone();
                    let cancel = cancel.clone();
                    let delete = delete.clone();
                    let name = lang.name;
                    let backend_key = lang.backend_key;
                    view! {
                        <div class="pkg-card">
                            <div class="pkg-icon">
                                <img src=format!("/assets/icons/{}.svg", lang.icon) alt=lang.name />
                            </div>
                            <div class="pkg-info">
                                <div class="pkg-name">{name}</div>
                                <div class="pkg-state">
                                    {move || {
                                        let installed = statuses.get().get(&name).copied().unwrap_or(false);
                                        let is_busy = busy.get().contains(&name);
                                        let color = if is_busy { "#228DF2" } else if installed { "#15AC91" } else { "#888" };
                                        let label = if is_busy { "Installing…" } else if installed { "Installed" } else { "Not Installed" };
                                        view! {
                                            <span class="pkg-dot" style=format!("background:{}", color)></span>
                                            <span style=format!("color:{}", color)>{label}</span>
                                        }
                                    }}
                                </div>
                            </div>
                            <div class="pkg-action">
                                {move || {
                                    let installed = statuses.get().get(&name).copied().unwrap_or(false);
                                    let is_busy = busy.get().contains(&name);
                                    if is_busy {
                                        let n = name;
                                        let cancel = cancel.clone();
                                        view! {
                                            <button class="btn-pkg-del" style="padding: 7px 18px;"
                                                on:click=move |_| cancel(n)>
                                                "Cancel"
                                            </button>
                                        }.into_any()
                                    } else if installed {
                                        let n = name;
                                        let bk = backend_key;
                                        let delete = delete.clone();
                                        view! {
                                            <button class="btn-pkg-del"
                                                on:click=move |_| delete(n, bk)>
                                                "Delete"
                                            </button>
                                        }.into_any()
                                    } else {
                                        let n = name;
                                        view! {
                                            <button class="btn-pkg-install"
                                                on:click=move |_| install(n)>
                                                "Install"
                                            </button>
                                        }.into_any()
                                    }
                                }}
                            </div>
                            {move || {
                                logs.get().get(&name).filter(|s| !s.is_empty()).map(|s| {
                                    view! {
                                        <div class="pkg-log">
                                            <pre>{s.clone()}</pre>
                                        </div>
                                    }
                                })
                            }}
                        </div>
                    }
                }).collect_view()}
            </div>
        }
    };

    view! {
        <div class="downloads-page">
            <AppBar title="Development Setup Hub".to_string() back=true />

            <p class="downloads-sub">
                "Configure compilers, runtimes, LSP services, and source control repositories with one-click automation."
            </p>

            <div class="tab-bar">
                {[LangCategory::Language, LangCategory::Framework, LangCategory::Tool].into_iter().map(|c| {
                    let tab = tab.clone();
                    view! {
                        <button
                            class=move || if tab.get() == c { "tab-btn active" } else { "tab-btn" }
                            on:click=move |_| tab.set(c)>
                            {c.label()}
                        </button>
                    }
                }).collect_view()}
            </div>

            <div class="tab-content">
                {move || tab_view(tab.get())}
            </div>

            <div class="git-clone-section">
                <div class="git-clone-title">
                    <LucideIcon name="git-branch" size="16" />
                    "Clone External Git Repository"
                </div>
                <div class="git-clone-row">
                    <input
                        type="text"
                        class="input"
                        placeholder="https://github.com/user/repo.git"
                        prop:value=move || git_url.get()
                        on:input=move |e: Event| git_url.set(event_target_value(&e))
                    />
                    <button class="btn btn-secondary" on:click=clone_git>
                        "Clone"
                    </button>
                </div>
                {move || {
                    let status = git_status.get();
                    if status.is_empty() { view! {}.into_any() } else {
                        view! {
                            <div class="git-clone-status">
                                "Status: "{status}
                                {move || if git_status.get() == "Cloning" {
                                    view! { <span class="git-elapsed">" • elapsed: "{git_elapsed.get()}"s"</span> }.into_any()
                                } else { view! {}.into_any() }}
                            </div>
                            <div class="git-clone-log"><pre>{git_logs.get()}</pre></div>
                        }.into_any()
                    }
                }}
            </div>
        </div>
    }
}
