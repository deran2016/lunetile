//! Plain sentences for every error the tools can report. The technical message stays
//! available under "자세히 보기" (details) for anyone helping.
use lunetile_core::error::{Code, Error};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ko,
    En,
}

impl Lang {
    pub fn pick(self, ko: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Ko => ko,
            Lang::En => en,
        }
    }
}

/// Specific messages first, then one sentence per error kind.
pub fn friendly(error: &Error, lang: Lang) -> &'static str {
    let message = error.message.as_str();
    let special: &[(&str, &str, &str)] = &[
        ("Game.exe does not match", "이 게임의 Game.exe가 RPG Maker 기본 실행 파일과 달라요. 원래 Game.exe가 있는 게임만 바꿀 수 있어요.", "This game's Game.exe is not the standard RPG Maker launcher. Only games with the original Game.exe can be converted."),
        ("Saves/ directory", "게임 폴더에 이미 Saves 폴더가 있어요. 다른 엔진의 저장 파일과 섞이지 않도록 멈췄어요.", "The game folder already has a Saves folder. Stopped so save files from different engines do not mix."),
        ("custom scripts must stay above Main", "직접 넣은 스크립트가 Main 아래에 있어요. RPG Maker 스크립트 편집기에서 Main 위로 옮겨 주세요.", "A script you added sits below Main. Move it above Main in the RPG Maker script editor."),
        ("user scripts belong in Materials", "직접 넣은 스크립트가 다른 자리에 있어요. RPG Maker VX Ace 스크립트 편집기에서 '▼ Materials' 아래로 옮겨 주세요.", "A script you added is in another place. Move it below '▼ Materials' in the RPG Maker VX Ace script editor."),
        ("edited stock script", "기본 스크립트가 바뀌어 있어요. 바꾼 내용은 '▼ Materials' 아래의 새 스크립트로 옮겨 주세요.", "A built-in script was edited. Move your changes into a new script below '▼ Materials'."),
        ("is missing or out of order", "기본 스크립트가 지워졌거나 순서가 바뀌었어요. 새 프로젝트에서 그 스크립트를 가져와 원래 자리에 넣어 주세요.", "A built-in script is missing or moved. Copy it from a new project and put it back in its place."),
        ("unreviewed source", "기본 스크립트가 바뀌어 있어요. 바꾼 내용은 Main 위의 새 스크립트로 옮겨 주세요.", "A built-in script was edited. Move your changes into a new script above Main."),
        ("Cannot write to", "이 위치에는 새 폴더를 만들 수 없어요. 게임 폴더를 바탕화면이나 문서 폴더로 복사한 뒤 다시 해 주세요.", "A new folder cannot be created here. Copy the game folder to your desktop or documents and try again."),
        ("Cannot replace Lunetile", "Lunetile 파일을 바꾸지 못했어요. 게임을 끄고 다시 눌러 주세요.", "The Lunetile file could not be replaced. Close the game and press the button again."),
        ("Game.ini: non-ASCII text requires explicit", "Game.ini 글자를 읽을 수 없어요.", "Game.ini text could not be read."),
        ("runtime binary missing", "이 도구에 Lunetile 실행 파일이 들어 있지 않아요. 도구를 다시 내려받아 주세요.", "This tool is missing the Lunetile runtime. Download the tool again."),
    ];
    for (needle, ko, en) in special {
        if message.contains(needle) {
            return lang.pick(ko, en);
        }
    }
    match error.code {
        Code::InvalidData => lang.pick("게임 파일 하나가 망가졌거나 알 수 없는 모양이에요.", "A game file is damaged or in an unknown format."),
        Code::Io => lang.pick("파일을 읽거나 쓰지 못했어요. 폴더가 열려 있거나 권한이 없는지 확인해 주세요.", "A file could not be read or written. Check that the folder is not locked and you have permission."),
        Code::OutputExists => lang.pick("같은 이름의 결과물이 이미 있어요. 아무것도 덮어쓰지 않았어요.", "Something with the same name already exists. Nothing was overwritten."),
        Code::UnsupportedProject => lang.pick("RPG Maker XP나 VX Ace 게임 폴더가 아니에요. Game.exe와 Data 폴더가 있는 폴더를 넣어 주세요.", "This is not an RPG Maker XP or VX Ace game folder. Drop the folder that has Game.exe and Data."),
        Code::NotConverted => lang.pick("아직 Lunetile로 바꾸지 않은 게임이에요. 먼저 바꾸기를 해 주세요.", "This game has not been converted to Lunetile yet. Convert it first."),
        Code::Encoding => lang.pick("게임 글자를 읽을 수 없어요. 다른 글자 방식을 골라 주세요.", "The game's text could not be read. Pick another text encoding."),
        Code::EditorRunning => lang.pick("RPG Maker가 켜져 있어요. RPG Maker를 닫고 다시 눌러 주세요.", "RPG Maker is open. Close it and press the button again."),
        Code::SyncConflict => lang.pick("스크립트가 양쪽에서 모두 바뀌었어요. 어느 쪽을 남길지 정해야 해요.", "The scripts changed on both sides. Decide which side to keep."),
        Code::Unreviewed => lang.pick("이 게임의 스크립트 중 아직 바꿀 수 없는 부분이 있어요.", "Some of this game's scripts cannot be converted yet."),
        Code::EventScripts => lang.pick("이벤트 안에 Ruby 코드가 있어요. 내용을 확인한 뒤 그대로 옮길지 골라 주세요.", "Events contain Ruby code. Look at it and choose whether to keep it."),
        Code::EventSyntax => lang.pick("이벤트 안의 Ruby 코드 중 새 엔진이 읽지 못하는 곳이 있어요. 아래 위치를 RPG Maker에서 고쳐 주세요.", "The new engine cannot read some of the Ruby code inside events. Fix the places listed below in RPG Maker."),
        Code::Internal => lang.pick("도구 안에서 예상하지 못한 문제가 생겼어요. 원래 게임은 그대로예요.", "Something unexpected went wrong inside the tool. The original game is unchanged."),
        Code::Helper => lang.pick("검사 도우미가 제대로 실행되지 않았어요. 도구를 다시 내려받아 주세요.", "The checking helper did not run correctly. Download the tool again."),
        Code::Runtime => lang.pick("게임 실행 파일이나 Lunetile 파일이 확인된 것과 달라요.", "The game launcher or the Lunetile file does not match the verified files."),
        Code::Links => lang.pick("게임 폴더 안에 바로가기 폴더(링크)가 있어요. 링크를 실제 폴더로 바꾼 뒤 다시 해 주세요.", "The game folder contains links. Replace them with real folders and try again."),
        Code::Usage => lang.pick("이 조합은 함께 쓸 수 없어요.", "These options cannot be used together."),
    }
}
