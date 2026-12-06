#[path = "../resources/windows_resources.rs"]
mod windows_resources;

fn main() {
    windows_resources::embed("Lunetile 도구", "Lunetile-Tools.exe");
}