//! 아이콘, 버전 정보, 매니페스트를 실행 파일에 넣는다. 버전은 Cargo.toml에서만 관리한다.

use std::{env, fs, path::Path};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security><requestedPrivileges>
      <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
    </requestedPrivileges></security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=app.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Windows에 기본으로 없는 VCRUNTIME140.dll을 실행 파일에 넣는다. 뷰어는 Tauri가 같은 일을 한다.
    static_vcruntime::metabuild();
    let out = env::var("OUT_DIR").unwrap();
    let out = Path::new(&out);
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let numeric = format!("{},0", version.replace('.', ","));
    let icon = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("app.ico");
    let icon = icon.display().to_string().replace('\\', "/");

    fs::write(out.join("app.manifest"), MANIFEST).unwrap();
    let rc = out.join("app.rc");
    fs::write(
        &rc,
        format!(
            r#"1 ICON "{icon}"
1 24 "app.manifest"
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "TraceLog Collector"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "tracelog"
      VALUE "OriginalFilename", "tracelog.exe"
      VALUE "ProductName", "TraceLog"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
        ),
    )
    .unwrap();
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
