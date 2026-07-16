use std::fs;

fn create_dir_for_path(path_str: &str) -> std::io::Result<()> {
    let path = std::path::Path::new(path_str);
    let dir_to_create = if path.extension().is_some()
        || path
            .file_name()
            .map_or(false, |n| n.to_string_lossy().starts_with('.'))
    {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    fs::create_dir_all(dir_to_create)
}

pub fn resolve_project_dir(path: &str) -> String {
    let (virtual_prefix, sub_dir) = if path.starts_with("/Codedroid_Projects") {
        (Some("/Codedroid_Projects"), "Codedroid_Projects")
    } else if path.starts_with("/Codedroid_Desktop") {
        (Some("/Codedroid_Desktop"), "Desktop")
    } else if path.starts_with("/Codedroid_Documents") {
        (Some("/Codedroid_Documents"), "Documents")
    } else {
        (None, "")
    };

    if let Some(prefix) = virtual_prefix {
        let relative_path = &path[prefix.len()..]; // e.g. "/project_name" or ""

        // Detect if we are running in Termux/Android
        let is_android = std::env::var("ANDROID_DATA").is_ok()
            || std::path::Path::new("/sdcard").exists()
            || std::path::Path::new("/storage/emulated/0").exists();

        if is_android {
            if sub_dir == "Codedroid_Projects" {
                // ponytail: compiler and build tools (e.g. Swift, Go, C/C++) require execution permissions (exec).
                // Shared storage (/sdcard) is mounted with 'noexec' by Android, which blocks execution.
                // Hence, projects are kept in the private home folder.
                let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
                let local_path = format!("{}/{}{}", home, sub_dir, relative_path);
                let _ = create_dir_for_path(&local_path);
                return local_path;
            }

            let android_folder = match sub_dir {
                "Desktop" => "Download/codedroid_desktop",
                "Documents" => "Documents/codedroid",
                _ => "Download/codedroid",
            };

            let sdcard_path = format!("/sdcard/{}{}", android_folder, relative_path);
            let emulated_path = format!("/storage/emulated/0/{}{}", android_folder, relative_path);

            if create_dir_for_path(&sdcard_path).is_ok() {
                sdcard_path
            } else if create_dir_for_path(&emulated_path).is_ok() {
                emulated_path
            } else {
                // Try Termux storage shortcut ~/storage/shared
                if let Ok(home) = std::env::var("HOME") {
                    let termux_shared = format!(
                        "{}/storage/shared/{}{}",
                        home, android_folder, relative_path
                    );
                    if create_dir_for_path(&termux_shared).is_ok() {
                        return termux_shared;
                    }
                }

                // Fallback to cache directory if shared storage isn't setup/permitted yet
                let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
                let cache_path = format!("{}/{}{}", home, sub_dir, relative_path);
                let _ = create_dir_for_path(&cache_path);
                cache_path
            }
        } else {
            // Default desktop path
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            let local_path = format!("{}/{}{}", home, sub_dir, relative_path);
            let _ = create_dir_for_path(&local_path);
            local_path
        }
    } else {
        // No virtual prefix. If already absolute, return as-is.
        // Otherwise treat as a bare project name under Codedroid_Projects/.
        if path.starts_with('/') {
            path.to_string()
        } else {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            let resolved = format!("{}/Codedroid_Projects/{}", home, path);
            let _ = create_dir_for_path(&resolved);
            resolved
        }
    }
}

/// Returns the machine's primary local-network IPv4 address (e.g. 192.168.x.x).
/// Falls back to "localhost" if it can't be determined.
#[allow(dead_code)]
pub fn get_local_ip() -> String {
    // Use a UDP socket trick: connect to a public address (no packet sent)
    // and read what local IP the OS chose for routing.
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                let ip = addr.ip().to_string();
                if ip != "0.0.0.0" && !ip.starts_with("127.") {
                    return ip;
                }
            }
        }
    }
    "localhost".to_string()
}

#[allow(dead_code)]
pub fn find_url_in_output(output: &str) -> Option<String> {
    // Look for patterns like http://localhost:5173 or http://127.0.0.1:3000 or http://192.168.1.5:8080
    let re = regex::Regex::new(r"http://([a-zA-Z0-9\.\-]+):(\d+)").unwrap();
    if let Some(caps) = re.captures(output) {
        let host = caps.get(1).map_or("localhost", |m| m.as_str());
        let port = caps.get(2).map_or("3000", |m| m.as_str());

        // Replace localhost / 127.0.0.1 / 0.0.0.0 with the real LAN IP
        // so that URLs work when opened from a mobile phone on the same WiFi.
        let resolved_host = if host == "localhost" || host == "127.0.0.1" || host == "0.0.0.0" {
            get_local_ip()
        } else {
            host.to_string()
        };

        return Some(format!("http://{}:{}", resolved_host, port));
    }
    None
}
pub fn extract_prefix(code: &str, line: u32, character: u32) -> String {
    let lines: Vec<&str> = code.split('\n').collect();
    if let Some(line_str) = lines.get(line as usize) {
        let line_str = line_str.strip_suffix('\r').unwrap_or(line_str);
        let char_idx = (character as usize).min(line_str.len());
        let before_cursor = &line_str[..char_idx];
        before_cursor
            .chars()
            .rev()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '!')
            .collect::<String>()
            .chars()
            .rev()
            .collect()
    } else {
        String::new()
    }
}

pub fn resolve_lsp_executable(lang: &str, cmd: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();

    // 1. Check if it's already in the PATH, returning the full path if resolved
    #[cfg(not(windows))]
    {
        if let Ok(output) = std::process::Command::new("which").arg(cmd).output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    return path;
                }
            }
        }
    }
    #[cfg(windows)]
    {
        if let Ok(output) = std::process::Command::new("where").arg(cmd).output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    let first_line = path.lines().next().unwrap_or("").to_string();
                    if !first_line.is_empty() {
                        return first_line;
                    }
                }
            }
        }
    }

    // 2. Check common installation directories.
    // Termux on Android uses $PREFIX = /data/data/com.termux/files/usr
    let termux_prefix =
        std::env::var("PREFIX").unwrap_or_else(|_| "/data/data/com.termux/files/usr".to_string());

    // 2b. Ask npm where its global bin actually lives — covers any custom
    // NPM_CONFIG_PREFIX (e.g. the app's usr dir) the static list might miss.
    let mut search_paths = vec![];
    if let Ok(out) = std::process::Command::new("npm")
        .args(["bin", "-g"])
        .output()
    {
        if let Ok(dir) = String::from_utf8(out.stdout) {
            let dir = dir.trim().to_string();
            if !dir.is_empty() {
                search_paths.push(format!("{}/{}", dir, cmd));
            }
        }
    }

    search_paths.extend(vec![
        // Termux (Android) — checked first on Android devices
        format!("{}/bin/{}", termux_prefix, cmd),
        // macOS Homebrew (Apple Silicon)
        format!("/opt/homebrew/bin/{}", cmd),
        // macOS Homebrew (Intel) / Linux
        format!("/usr/local/bin/{}", cmd),
        // Linux system bin
        format!("/usr/bin/{}", cmd),
        // npm global installs (cross-platform)
        format!("{}/.npm-global/bin/{}", home, cmd),
        // Go binaries
        format!("{}/go/bin/{}", home, cmd),
        // Alpine PRoot paths
        format!("{}/alpine/usr/local/bin/{}", home, cmd),
        format!("{}/alpine/usr/bin/{}", home, cmd),
        format!("{}/alpine/bin/{}", home, cmd),
    ]);

    // Language specific paths
    match lang {
        "ruby" => {
            // Check user gems (common on macOS/Linux)
            if let Ok(entries) = std::fs::read_dir(format!("{}/.gem/ruby", home)) {
                for entry in entries.flatten() {
                    let bin_path = entry.path().join("bin").join(cmd);
                    search_paths.push(bin_path.to_string_lossy().to_string());
                }
            }
        }
        "go" => {
            search_paths.push(format!("{}/go/bin/{}", home, cmd));
        }
        "python" => {
            search_paths.push(format!("{}/.local/bin/{}", home, cmd));
            // Termux Python packages
            search_paths.push(format!("{}/bin/{}", termux_prefix, cmd));
        }
        "javascript" | "typescript" | "jsx" | "tsx" | "vue" | "svelte" | "angular" => {
            // npm global (cross-platform)
            search_paths.push(format!("{}/.npm-global/bin/{}", home, cmd));
            search_paths.push(format!("{}/node_modules/.bin/{}", home, cmd));
            // Termux npm global location
            search_paths.push(format!("{}/lib/node_modules/.bin/{}", termux_prefix, cmd));
        }
        "kotlin" => {
            // npm install -g puts the wrapper at $PREFIX/bin/ and the actual
            // JVM binary at $PREFIX/lib/node_modules/kotlin-language-server/server/bin/
            // GitHub releases install lands at $HOME/.kotlin-language-server/server/bin/
            search_paths.push(format!("{}/.kotlin-language-server/server/bin/kotlin-language-server", home));
            search_paths.push(format!("{}/lib/node_modules/kotlin-language-server/server/bin/kotlin-language-server", termux_prefix));
            search_paths.push(format!("{}/lib/node_modules/.bin/kotlin-language-server", termux_prefix));
            search_paths.push(format!("{}/.npm-global/lib/node_modules/kotlin-language-server/server/bin/kotlin-language-server", home));
            search_paths.push("/usr/share/kotlin/kotlinc/bin/kotlin-language-server".to_string());
            search_paths.push("/usr/share/kotlin/bin/kotlin-language-server".to_string());
            search_paths.push(format!("/opt/homebrew/bin/{}", cmd));
            search_paths.push(format!("/usr/local/bin/{}", cmd));
            search_paths.push(format!("{}/bin/{}", termux_prefix, cmd));
        }
        "swift" => {
            search_paths.push("/usr/bin/sourcekit-lsp".to_string());
            // Common path on macOS with Xcode
            search_paths.push("/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/bin/sourcekit-lsp".to_string());
        }
        "csharp" => {
            search_paths.push(format!("{}/.dotnet/tools/{}", home, cmd));
        }
        _ => {}
    }

    let mut resolved_path = None;
    for path in &search_paths {
        if std::path::Path::new(path).exists() {
            resolved_path = Some(path.clone());
            break;
        }
    }

    // 3. Last resort: scan the real PATH (execvp-style) so a binary that is
    //    genuinely on PATH still resolves even when `which` is unavailable in
    //    the sandbox (e.g. minimal Android envs) or lives outside our static
    //    list. This keeps resolution consistent with what `Command::new` spawns.
    if resolved_path.is_none() {
        if let Ok(path_env) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_env) {
                let candidate = dir.join(cmd);
                if candidate.exists() {
                    resolved_path = Some(candidate.to_string_lossy().to_string());
                    break;
                }
            }
        }
    }

    if let Some(path) = resolved_path {
        log_message(&format!("🔍 [LSP Resolution] Resolved '{}' for language '{}' to '{}'", cmd, lang, path));
        path
    } else {
        log_message(&format!(
            "⚠️ [LSP Resolution] Could not find executable '{}' for language '{}' in searched paths: {:?}",
            cmd, lang, search_paths
        ));
        cmd.to_string()
    }
}

/// Best-effort install of a missing LSP server so language features self-heal
/// even if the language-setup step was skipped, failed, or its files were
/// wiped by a bootstrap reconcile. Returns true if the server binary is now
/// resolvable.
///
/// `lang` is the language key; `bin` is the LSP executable we need. We only
/// attempt an install when the binary is genuinely missing (resolver returned
/// the bare name), so already-working languages are untouched.
/// Returns the LSP executable name associated with a language key (used by
/// `ensure_lsp_installed` to check presence after a one-time install attempt).
fn lsp_bin_for(lang: &str) -> &'static str {
    match lang {
        "javascript" | "typescript" | "jsx" | "tsx" => "typescript-language-server",
        "html" => "vscode-html-language-server",
        "css" => "vscode-css-language-server",
        "vue" => "vue-language-server",
        "svelte" => "svelteserver",
        "angular" => "ngserver",
        "rust" => "rust-analyzer",
        "kotlin" => "kotlin-language-server",
        "csharp" => "csharp-ls",
        _ => "",
    }
}

pub fn ensure_lsp_installed(lang: &str) -> bool {
    use std::sync::{OnceLock, Mutex};
    static ATTEMPTED: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    let attempted = ATTEMPTED.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    // Only attempt an install once per language per process, so a missing
    // server doesn't trigger `npm install` on every keystroke.
    if attempted.lock().unwrap().contains(lang) {
        let bin = lsp_bin_for(lang);
        return resolve_lsp_executable(lang, bin) != bin;
    }
    attempted.lock().unwrap().insert(lang.to_string());

    let (bin, install): (&str, &str) = match lang {
        "javascript" | "typescript" | "jsx" | "tsx" => (
            "typescript-language-server",
            "npm install -g typescript@5 typescript-language-server vscode-langservers-extracted",
        ),
        "html" => (
            "vscode-html-language-server",
            "npm install -g vscode-langservers-extracted",
        ),
        "css" => (
            "vscode-css-language-server",
            "npm install -g vscode-langservers-extracted",
        ),
        "vue" => (
            "vue-language-server",
            "npm install -g @vue/language-server typescript@5 tsx",
        ),
        "svelte" => (
            "svelteserver",
            "npm install -g svelte-language-server typescript@5 tsx",
        ),
        "angular" => (
            "ngserver",
            "npm install -g @angular/language-server typescript@5 tsx",
        ),
        "rust" => (
            "rust-analyzer",
            "pkg install -y rust-analyzer 2>/dev/null || cargo install rust-analyzer 2>/dev/null || true",
        ),
        "kotlin" => (
            "kotlin-language-server",
            // pkg install fails (not in Termux main repo); fallback to GitHub releases.
            // Write to $HOME (always writable). wget often not installed, skip it.
            // Patch DEFAULT_JVM_OPTS to remove nested double-quotes that cause ClassNotFoundException on Android.
            "mkdir -p $HOME/.kotlin-language-server && \
            curl -fsSL https://github.com/fwcd/kotlin-language-server/releases/latest/download/server.zip \
              -o $HOME/kls.zip && \
            unzip -o $HOME/kls.zip -d $HOME/.kotlin-language-server/ && \
            sed -i '/DEFAULT_JVM_OPTS=/s/'\\''\"-D/\"-D/g' $HOME/.kotlin-language-server/server/bin/kotlin-language-server && \
            sed -i '/DEFAULT_JVM_OPTS=/s/\"'\\''/\"/g' $HOME/.kotlin-language-server/server/bin/kotlin-language-server && \
            termux-fix-shebang $HOME/.kotlin-language-server/server/bin/kotlin-language-server && \
            chmod +x $HOME/.kotlin-language-server/server/bin/kotlin-language-server && \
            mkdir -p $HOME/.config/kotlin-language-server && \
            echo '#!/bin/sh' > $HOME/.config/kotlin-language-server/classpath && \
            echo 'echo \"$HOME/.kotlin-language-server/server/lib/kotlin-stdlib-2.1.0.jar:$HOME/.kotlin-language-server/server/lib/kotlin-reflect-2.1.0.jar:$HOME/.kotlin-language-server/server/lib/kotlin-stdlib-jdk8-2.1.0.jar:$HOME/.kotlin-language-server/server/lib/kotlin-stdlib-jdk7-2.1.0.jar\"' >> $HOME/.config/kotlin-language-server/classpath && \
            termux-fix-shebang $HOME/.config/kotlin-language-server/classpath && \
            chmod +x $HOME/.config/kotlin-language-server/classpath && \
            rm -f $HOME/kls.zip",
        ),
        "csharp" => (
            "csharp-ls",
            "dotnet tool install -g csharp-ls || true",
        ),
        _ => return true,
    };

    // JS/TS need a compatible TypeScript (v5); v7 breaks typescript-language-server
    // even when the server binary itself is already installed. Pin it regardless.
    if matches!(lang, "javascript" | "typescript" | "jsx" | "tsx") {
        let _ = std::process::Command::new("sh")
            .args(["-c", "npm install -g typescript@5 2>/dev/null || true"])
            .output();
    }

    // Already present at a real path?
    if resolve_lsp_executable(lang, bin) != bin {
        return true;
    }

    log_message(&format!(
        "⚠️ [LSP] '{}' missing for '{}' — attempting install: {}",
        bin, lang, install
    ));
    // Use Termux's sh so that pkg/curl/wget/unzip are on PATH.
    // Android's /system/bin/sh has none of those tools.
    let termux_prefix = std::env::var("PREFIX")
        .unwrap_or_else(|_| "/data/data/com.termux/files/usr".to_string());
    let home = std::env::var("HOME").unwrap_or_default();
    let tmpdir = std::env::var("TMPDIR")
        .unwrap_or_else(|_| format!("{}/tmp", termux_prefix));
    let termux_sh = format!("{}/bin/sh", termux_prefix);
    let sh_cmd = if std::path::Path::new(&termux_sh).exists() {
        termux_sh
    } else {
        "sh".to_string()
    };
    // Prepend Termux bin to PATH so pkg/curl/wget/unzip resolve correctly.
    let base_path = std::env::var("PATH").unwrap_or_default();
    let full_path = format!("{}/bin:{}", termux_prefix, base_path);
    let install_result = std::process::Command::new(&sh_cmd)
        .env("HOME", &home)
        .env("PREFIX", &termux_prefix)
        .env("PATH", &full_path)
        .env("TMPDIR", &tmpdir)
        .args(["-c", install])
        .output();
    match install_result {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            log_message(&format!(
                "[LSP Install] exit={} stdout='{}' stderr='{}'",
                out.status.code().unwrap_or(-1),
                stdout.trim().chars().take(300).collect::<String>(),
                stderr.trim().chars().take(300).collect::<String>(),
            ));
        }
        Err(e) => {
            log_message(&format!("[LSP Install] failed to spawn sh: {}", e));
        }
    }

    resolve_lsp_executable(lang, bin) != bin
}

/// Resolve the Python LSP (`pylsp`). `python-lsp-server` installs a `pylsp`
/// console script, but on some environments (e.g. Termux/Android without a
/// symlinked bin, or venvs) the script is not on the spawned process PATH while
/// the `python3` interpreter is. In that case fall back to `python3 -m pylsp`,
/// which always resolves through the active interpreter.
///
/// Returns `(cmd, args)` suitable for `Command::new(cmd).args(args)`.
pub fn resolve_pylsp() -> (String, Vec<String>) {
    // 1. Prefer the dedicated `pylsp` script if it resolves cleanly.
    let direct = resolve_lsp_executable("python", "pylsp");
    if direct != "pylsp" {
        return (direct, vec![]);
    }

    // 2. Resolve `python3` (or `python`) and run the module.
    let python_candidates = ["python3", "python"];
    let home = std::env::var("HOME").unwrap_or_default();
    let termux_prefix =
        std::env::var("PREFIX").unwrap_or_else(|_| "/data/data/com.termux/files/usr".to_string());

    for py in python_candidates {
        let mut found = None;

        // `which` check
        #[cfg(not(windows))]
        {
            if let Ok(output) = std::process::Command::new("which").arg(py).output() {
                if output.status.success() {
                    found = Some(py.to_string());
                }
            }
        }

        // Common explicit locations
        if found.is_none() {
            let explicit = [
                format!("{}/bin/{}", termux_prefix, py),
                format!("{}/.local/bin/{}", home, py),
                format!("/opt/homebrew/bin/{}", py),
                format!("/usr/local/bin/{}", py),
                format!("/usr/bin/{}", py),
            ];
            for p in explicit {
                if std::path::Path::new(&p).exists() {
                    found = Some(p);
                    break;
                }
            }
        }

        if let Some(py_path) = found {
            log_message(&format!(
                "🔍 [LSP Resolution] Using '{} -m pylsp' for Python LSP",
                py_path
            ));
            return (py_path, vec!["-m".to_string(), "pylsp".to_string()]);
        }
    }

    // 3. Last resort: rely on PATH to locate `pylsp` or `python3`.
    log_message("⚠️ [LSP Resolution] Falling back to bare 'pylsp' for Python LSP");
    ("pylsp".to_string(), vec![])
}

/// Dynamically resolve the TypeScript SDK `lib` directory.
/// Searches Termux, npm-global, Homebrew, /usr/local, and /usr/lib in order.
pub fn resolve_typescript_sdk() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    let termux_prefix =
        std::env::var("PREFIX").unwrap_or_else(|_| "/data/data/com.termux/files/usr".to_string());

    let candidates = vec![
        // Termux global npm modules
        format!("{}/lib/node_modules/typescript/lib", termux_prefix),
        // npm global (~/.npm-global)
        format!("{}/.npm-global/lib/node_modules/typescript/lib", home),
        // macOS Homebrew (Apple Silicon)
        "/opt/homebrew/lib/node_modules/typescript/lib".to_string(),
        // macOS Homebrew (Intel) / Linux
        "/usr/local/lib/node_modules/typescript/lib".to_string(),
        // Linux system npm
        "/usr/lib/node_modules/typescript/lib".to_string(),
        // Local node_modules fallback
        format!("{}/node_modules/typescript/lib", home),
    ];

    for path in candidates {
        if std::path::Path::new(&path).exists() {
            return path;
        }
    }

    // Last resort: let the LSP server figure it out itself
    "/usr/local/lib/node_modules/typescript/lib".to_string()
}

pub fn setup_env_path() {
    let mut paths = Vec::new();

    let home =
        std::env::var("HOME").unwrap_or_else(|_| "/data/data/com.termux/files/home".to_string());

    paths.push(format!("{}/.cargo/bin", home));
    paths.push(format!("{}/.local/bin", home));
    paths.push(format!("{}/.npm-global/bin", home));
    paths.push(format!("{}/.dotnet/tools", home));
    paths.push(format!("{}/go/bin", home));

    // Alpine Linux PRoot paths (tools installed inside the distro are available here
    // via proot wrappers, or when commands are invoked inside the PRoot shell)
    let alpine_root = format!("{}/alpine", home);
    paths.push(format!("{}/usr/local/bin", alpine_root));
    paths.push(format!("{}/usr/bin", alpine_root));
    paths.push(format!("{}/bin", alpine_root));
    paths.push(format!("{}/usr/local/sbin", alpine_root));
    paths.push(format!("{}/usr/sbin", alpine_root));
    paths.push(format!("{}/sbin", alpine_root));

    paths.push("/opt/homebrew/bin".to_string());
    paths.push("/opt/homebrew/sbin".to_string());
    paths.push("/usr/local/bin".to_string());
    paths.push("/usr/local/sbin".to_string());
    paths.push("/usr/bin".to_string());
    paths.push("/bin".to_string());
    paths.push("/usr/sbin".to_string());
    paths.push("/sbin".to_string());

    if let Ok(prefix) = std::env::var("PREFIX") {
        paths.push(format!("{}/bin", prefix));
    } else {
        paths.push("/data/data/com.termux/files/usr/bin".to_string());
    }

    // Expose Alpine root for other modules
    std::env::set_var("ALPINE_ROOT", &alpine_root);

    let current_path = std::env::var("PATH").unwrap_or_default();
    let split_char = if cfg!(windows) { ';' } else { ':' };

    let mut unique_paths = Vec::new();
    for p in paths {
        let p_trimmed = p.trim();
        if !p_trimmed.is_empty() && !unique_paths.contains(&p_trimmed.to_string()) {
            unique_paths.push(p_trimmed.to_string());
        }
    }

    for p in current_path.split(split_char) {
        let p_trimmed = p.trim();
        if !p_trimmed.is_empty() && !unique_paths.contains(&p_trimmed.to_string()) {
            unique_paths.push(p_trimmed.to_string());
        }
    }

    let new_path = unique_paths.join(&split_char.to_string());
    std::env::set_var("PATH", new_path);

    // Find a writable temp directory from candidates to prevent permission or presence issues
    let mut resolved_tmp = "/tmp".to_string();
    let candidates = vec![
        std::env::var("TMPDIR").unwrap_or_default(),
        std::env::var("TEMP").unwrap_or_default(),
        std::env::var("TMP").unwrap_or_default(),
        "/tmp".to_string(),
        "/var/tmp".to_string(),
        "/data/data/com.termux/files/usr/tmp".to_string(),
        format!("{}/.tmp", home),
        format!("{}/tmp", home),
    ];

    for candidate in candidates {
        if candidate.is_empty() {
            continue;
        }
        let path = std::path::Path::new(&candidate);
        
        // Ensure path directory structure exists
        if !path.exists() {
            let _ = std::fs::create_dir_all(path);
        }
        
        if path.exists() {
            // Test if it is writable
            let test_file = path.join(".codedroid_tmp_test");
            if std::fs::write(&test_file, "test").is_ok() {
                let _ = std::fs::remove_file(test_file);
                resolved_tmp = candidate;
                break;
            }
        }
    }

    std::env::set_var("TMPDIR", &resolved_tmp);
    std::env::set_var("TMP", &resolved_tmp);
    std::env::set_var("TEMP", &resolved_tmp);

    // ponytail: dotnet SDK environment setup for global tools like csharp-ls inside Termux
    let prefix = std::env::var("PREFIX").unwrap_or_else(|_| "/data/data/com.termux/files/usr".to_string());
    let dotnet_root = format!("{}/lib/dotnet", prefix);
    if std::path::Path::new(&dotnet_root).exists() {
        std::env::set_var("DOTNET_ROOT", &dotnet_root);
        if let Ok(entries) = std::fs::read_dir(format!("{}/sdk", dotnet_root)) {
            let mut versions: Vec<String> = entries
                .flatten()
                .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            versions.sort();
            if let Some(latest_version) = versions.last() {
                let msbuild_sdks = format!("{}/sdk/{}/Sdks", dotnet_root, latest_version);
                std::env::set_var("MSBuildSDKsPath", msbuild_sdks);
            }
        }
        // Prevent ICU/globalization crashes in the BuildHost subprocess on Android
        std::env::set_var("DOTNET_SYSTEM_GLOBALIZATION_INVARIANT", "1");
        std::env::set_var("DOTNET_NOLOGO", "1");
    }
}

use std::sync::{OnceLock, Mutex};

pub static LOGS_BUFFER: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

pub fn log_message(msg: &str) {
    println!("{}", msg);
    let buffer = LOGS_BUFFER.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut lock) = buffer.lock() {
        lock.push(msg.to_string());
        if lock.len() > 1000 {
            lock.remove(0);
        }
    }
}

pub fn get_logs() -> Vec<String> {
    let buffer = LOGS_BUFFER.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(lock) = buffer.lock() {
        lock.clone()
    } else {
        Vec::new()
    }
}

pub fn escape_shell_arg(arg: &str) -> String {
    if arg.is_empty() {
        return "''".to_string();
    }
    format!("'{}'", arg.replace('\'', "'\\''"))
}


