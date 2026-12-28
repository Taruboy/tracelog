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

/// 아이콘(BGRA)의 대표 색 `#RRGGBB`. 색상환을 36칸으로 나눠 선명한 픽셀이 가장 많이 모인 곳을
/// 고른다. 무채색 아이콘이면 전체 평균이다.
pub fn dominant_color(bgra: &[u8]) -> Option<String> {
    const BINS: usize = 36;
    /// 이보다 옅은 색은 무채색으로 본다.
    const MIN_CHROMA: u8 = 48;
    /// 선명한 픽셀이 이 비율에 못 미치면 무채색 아이콘으로 본다.
    const MIN_SHARE: f32 = 0.02;

    // 오래된 32비트 아이콘은 알파가 모두 0이다. 이때는 불투명한 것으로 읽는다.
    let has_alpha = bgra.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    let mut bins = [[0f32; 4]; BINS]; // 칸마다 가중치를 곱한 [r, g, b]의 합과 가중치
    let mut all = [0f32; 4];
    let add = |to: &mut [f32; 4], rgb: [u8; 3], weight: f32| {
        for (sum, c) in to.iter_mut().zip(rgb) {
            *sum += f32::from(c) * weight;
        }
        to[3] += weight;
    };
    for p in bgra.as_chunks::<4>().0 {
        if has_alpha && p[3] < 128 {
            continue;
        }
        let rgb @ [r, g, b] = [p[2], p[1], p[0]];
        add(&mut all, rgb, 1.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = max - min;
        if chroma >= MIN_CHROMA {
            let [r, g, b, c] = [r, g, b, chroma].map(f32::from);
            let hue = if max == rgb[0] {
                (g - b) / c
            } else if max == rgb[1] {
                (b - r) / c + 2.0
            } else {
                (r - g) / c + 4.0
            };
            let bin = (hue.rem_euclid(6.0) / 6.0 * BINS as f32) as usize % BINS;
            add(&mut bins[bin], rgb, c / 255.0);
        }
    }

    // 같은 색이 칸 경계에 걸려도 나뉘지 않도록 양옆 칸까지 합쳐 비교한다.
    let vivid = (0..BINS)
        .map(|i| {
            let near = [bins[(i + BINS - 1) % BINS], bins[i], bins[(i + 1) % BINS]];
            std::array::from_fn(|k| near.iter().map(|bin| bin[k]).sum())
        })
        .max_by(|a: &[f32; 4], b| a[3].total_cmp(&b[3]))?;
    let [r, g, b, n] = if vivid[3] >= all[3] * MIN_SHARE {
        vivid
    } else {
        all
    };
    let byte = |sum: f32| (sum / n).round() as u8;
    (n > 0.0).then(|| format!("#{:02X}{:02X}{:02X}", byte(r), byte(g), byte(b)))
}

#[derive(Debug)]
pub struct Apps {
    path: PathBuf,
    list: Vec<App>,
    /// 이번 실행에서 색을 찾아 본 앱.
    color_tried: Vec<u16>,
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
            color_tried: Vec::new(),
            dirty: false,
        })
    }

    /// 색을 모르는 앱이면 `color`로 찾는다. 실패한 앱은 이번 실행에서 다시 찾지 않는다.
    pub fn id_for(&mut self, exe_name: &str, color: impl FnOnce() -> Option<String>) -> u16 {
        let wanted = exe_name.to_lowercase();
        let known = self
            .list
            .iter()
            .position(|a| a.exe_name.to_lowercase() == wanted);
        let index = match known {
            Some(i) => i,
            None => {
                let last = self.list.iter().map(|a| a.id).max();
                let Some(id) = last.map_or(Some(APP_FIRST), |m| m.checked_add(1)) else {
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
                self.list.len() - 1
            }
        };
        let app = &mut self.list[index];
        if app.color_hex.is_none() && !self.color_tried.contains(&app.id) {
            self.color_tried.push(app.id);
            app.color_hex = color();
            self.dirty |= app.color_hex.is_some();
        }
        app.id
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
