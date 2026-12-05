"""Locate and run the Rust `lunetile` CLI (tools/studio) for tests.

Build it first: cargo build --release --manifest-path tools/studio/Cargo.toml
(LUNETILE_CLI may point at another build). The CLI embeds the runtime build/
binaries at compile time, so rebuild it after rebuilding the runtime.
"""
import os,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]

def find_cli():
 if os.environ.get('LUNETILE_CLI'):return Path(os.environ['LUNETILE_CLI'])
 for profile in ('release','debug'):
  path=ROOT/'tools/studio/target'/profile/'lunetile.exe'
  if path.is_file():return path
 return None

CLI=find_cli()
AVAILABLE=CLI is not None and CLI.is_file()
SKIP_REASON='lunetile CLI not built (cargo build --release --manifest-path tools/studio/Cargo.toml)'

def run(*arguments,env=None,toolkit=None):
 """Run the CLI with text output; toolkit keeps extracted helpers out of %LOCALAPPDATA%."""
 environment=dict(os.environ,**(env or {}))
 if toolkit:environment['LUNETILE_TOOLKIT_DIR']=str(toolkit)
 return subprocess.run([str(CLI),*map(str,arguments)],capture_output=True,text=True,encoding='utf-8',errors='replace',env=environment)
