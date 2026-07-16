# Project Structure

Full directory layout of the CodeDroid repository. The README keeps only the two
core Rust crates (backend + client-side frontend); this file holds the complete
tree including the native wrapper apps and supporting scripts.

```
CodeDroid Root
├── codedroid_api/                 # Rust backend (Axum HTTP server)
│   ├── src/
│   │   ├── main.rs                # Server setup, routing tables, and CORS policies
│   │   ├── lib.rs                 # Shared library root re-exporting modules
│   │   ├── models.rs              # Parameter schema definitions & conversion methods
│   │   ├── handlers.rs            # Request interceptors mapping inputs to file system and compilers
│   │   ├── lsp.rs                 # Custom JSON-RPC stdin/stdout manager for running LSPs
│   │   ├── terminal.rs            # PTY shell session lifecycle and process terminal coordinators
│   │   ├── git.rs                 # Local git repository managers & AI commit message analyzers
│   │   ├── live_server.rs         # Static server watching file system updates & reload injections
│   │   ├── runner.rs              # Shell executor engine coordinating processes per runtime
│   │   ├── error_suggestions.rs   # Rule-based diagnostic suggestions compiler
│   │   ├── diagnostics.rs         # Asynchronous polling coordinator waiting for LSP diagnostics
│   │   ├── install_language.rs    # Language toolchain installer & setup orchestrator
│   │   └── utils.rs               # Path, port, IP resolving & string manipulators
│   ├── test_project/              # Sample project used by integration tests
│   ├── .cargo/config.toml         # Cross-compile / linker configuration
│   ├── Cargo.toml                 # Backend rust configurations & dependencies
│   └── Cargo.lock
│
├── codedroid_frontend/            # Rust client-side frontend (WASM)
│   ├── src/
│   │   ├── main.rs                # App bootstrapping and entry point
│   │   ├── api.rs                 # Async web request client wrapping the backend API
│   │   ├── store.rs               # LocalStorage reactive store wrappers
│   │   ├── models.rs              # Client API data contract mirroring models
│   │   ├── components/            # Shared UI components
│   │   │   ├── mod.rs
│   │   │   ├── app_bar.rs         # Top application bar
│   │   │   ├── icon.rs            # Language/file icon resolver
│   │   │   ├── new_project_modal.rs
│   │   │   └── snackbar.rs        # Toast notifications
│   │   └── pages/
│   │       ├── mod.rs
│   │       ├── home.rs            # Project selection UI, metadata tables, templates builder
│   │       ├── settings.rs        # Port definitions, custom server URL forms
│   │       ├── docs.rs            # Reference manuals and language-specific instructions
│   │       ├── downloads.rs       # Manage language packages downloads
│   │       ├── terminal.rs        # Dedicated full screen terminal page
│   │       └── editor/            # Editor core page
│   │           ├── mod.rs         # Shell drawer, tabs manager, file navigators, previews
│   │           ├── code_area.rs   # Autocomplete dropdowns, syntax triggers, scroll synchronizers
│   │           ├── components.rs  # Resize grid panel handles, footer consoles, layout tabs
│   │           ├── context_menu.rs
│   │           ├── error_popover.rs
│   │           ├── git_panel.rs   # Source control UI, staging, line-diff viewers, AI message inputs
│   │           ├── hover.rs
│   │           ├── inline_edit.rs
│   │           ├── outline.rs
│   │           ├── preview.rs
│   │           ├── search_bar.rs   # Project-wide regex finder UI
│   │           ├── suggestions.rs
│   │           ├── utils.rs        # Syntect themes converter mapping styles
│   │           ├── agent_panel/    # Coding copilot assistant conversation drawers
│   │           │   ├── mod.rs
│   │           │   ├── llm.rs
│   │           │   ├── read_file.rs
│   │           │   ├── write_file.rs
│   │           │   ├── delete_file.rs
│   │           │   ├── list_dir.rs
│   │           │   ├── scan_project.rs
│   │           │   ├── search_grep.rs
│   │           │   ├── run_command.rs
│   │           │   ├── get_definition.rs
│   │           │   ├── propose_diff.rs
│   │           │   ├── diff.rs
│   │           │   └── tool_call.rs
│   │           └── operations/      # File & editor operations
│   │               ├── mod.rs
│   │               ├── open_file.rs
│   │               ├── close_tab.rs
│   │               ├── save_current.rs
│   │               ├── create_file.rs
│   │               ├── create_folder.rs
│   │               ├── delete_entry.rs
│   │               ├── move_entry.rs
│   │               ├── paste_entry.rs
│   │               ├── sync_project.rs
│   │               ├── sync_from_disk.rs
│   │               ├── format_code.rs
│   │               ├── run_code.rs
│   │               ├── stop_code.rs
│   │               ├── add_dep.rs
│   │               ├── on_select.rs
│   │               ├── on_click_problem.rs
│   │               ├── on_click_reference.rs
│   │               ├── trigger_definition.rs
│   │               ├── trigger_references.rs
│   │               ├── trigger_diagnostics.rs
│   │               └── check_error_at_cursor.rs
│   ├── assets/icons/              # Language/filetype SVG icons
│   ├── style.css
│   ├── dist/                      # Compiled WASM bundle output
│   ├── Cargo.toml                 # Frontend WASM configurations & packages
│   └── Cargo.lock
│
├── apps/                          # Native client wrappers
│   ├── tauri_desktop/             # Tauri wrapper (macOS / Windows / Linux)
│   ├── sync_assets.sh             # Asset synchronization builder script
│   └── README.md
│
├── docs/                          # Documentation & language guides
│   ├── languages/                 # Per-language setup markdown (rust, go, dart, ...)
│   ├── README.md
│   ├── NETWORK_ACCESS.md
│   └── GITHUB_SETUP.md            # GitHub authentication setup guide
│
├── assets/                        # UI screenshots used by README
├── build_api.sh                   # Build the Rust API binary
├── build_android_binaries.sh      # Cross-compile API for Android/Linux
├── install.sh                     # Installer script
├── run.sh                         # Launch script
├── CONTRIBUTING.md
├── TERMUX_SETUP.md
└── README.md
```
