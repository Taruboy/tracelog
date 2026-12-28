//! `apps.json`: 앱 ID와 실행 파일 이름의 대응. 전체 경로는 사용자 이름이 들어갈 수 있어 저장하지 않는다.

use crate::format::{APP_FIRST, APP_UNKNOWN};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Serialize, Deserialize)]
pub struct App {
    pub id: u16,
    pub exe_name: String,
    pub display_name: String,
    pub color_hex: Option<String>,
}

#[derive(Debug)]
pub struct Apps {
    path: PathBuf,
    list: Vec<App>,
    dirty: bool,
}

impl Apps {
    /// 파일이 손상되었으면 실패한다. 새로 시작하면 기존 기록의 ID가 다른 앱을 가리키게 된다.
    pub fn load(data_dir: &Path) -> io::Result<Self> {
        let path = data_dir.join("apps.json");
        let list = match fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        Ok(Apps {
            path,
            list,
            dirty: false,
        })
    }

    pub fn id_for(&mut self, exe_name: &str) -> u16 {
        let wanted = exe_name.to_lowercase();
        if let Some(a) = self
            .list
            .iter()
            .find(|a| a.exe_name.to_lowercase() == wanted)
        {
            return a.id;
        }
        let Some(id) = self
            .list
            .iter()
            .map(|a| a.id)
            .max()
            .map_or(Some(APP_FIRST), |m| m.checked_add(1))
        else {
            return APP_UNKNOWN;
        };
        let display_name = wanted
            .strip_suffix(".exe")
            .and_then(|s| exe_name.get(..s.len()));
        self.list.push(App {
            id,
            display_name: display_name.unwrap_or(exe_name).to_owned(),
            exe_name: exe_name.to_owned(),
            color_hex: None,
        });
        self.dirty = true;
        id
    }

    /// 바뀐 내용이 있을 때만 저장한다. 도중에 꺼져도 기존 파일이 남도록 바꿔치기한다.
    pub fn save(&mut self) -> io::Result<()> {
        if self.dirty {
            fs::create_dir_all(self.path.parent().unwrap_or(Path::new(".")))?;
            let tmp = self.path.with_extension("json.tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(&self.list)?)?;
            fs::rename(&tmp, &self.path)?;
            self.dirty = false;
        }
        Ok(())
    }
}
