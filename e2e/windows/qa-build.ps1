# The installer and the QA build that the AI QA installs (never shipped), in
# `qa-build/`. The workflow keeps them by what goes into them, this recipe
# included, so a change here builds them again.

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

cargo xtask package
New-Item -ItemType Directory -Force qa-build | Out-Null
Copy-Item target/package/Bardo-Setup-*.exe qa-build/
cargo build -p bardo-ui --release --locked --features showcase,qa-replay,qa-plant
Copy-Item target/release/bardo.exe qa-build/
