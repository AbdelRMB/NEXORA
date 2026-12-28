//! `cargo xtask package --msix`: the package sent to the Microsoft Store,
//! which signs it. It is not signed here, so Windows only installs it from
//! the Store, or unpacked on a computer in developer mode.
//!
//! The name and the publisher are those Partner Center gives to the product
//! (`NEXORA_STORE_*`); without them, the package is only good for tests.

use std::path::{Path, PathBuf};

use resvg::{tiny_skia, usvg};

use crate::version::{Stage, Version};
use crate::{package, tools};

/// The oldest Windows accepted: Windows 10, version 2004.
const MIN_WINDOWS: &str = "10.0.19041.0";
/// The newest Windows it was tried on.
const TESTED_WINDOWS: &str = "10.0.26100.0";

/// The texts Windows shows, in each language of NEXORA; the first one is
/// the default.
const DESCRIPTIONS: [(&str, &str); 2] = [
    (
        "en-US",
        "Projects, Git, terminals, tasks and notes of a developer in one window.",
    ),
    (
        "fr-FR",
        "Les projets, Git, les terminaux, les tâches et les notes d’un développeur dans une seule fenêtre.",
    ),
];

/// The images: name, width, height, and the part of the height the icon
/// takes, in percent.
const IMAGES: [(&str, u32, u32, u32); 13] = [
    ("StoreLogo.scale-100", 50, 50, 100),
    ("StoreLogo.scale-200", 100, 100, 100),
    ("Square44x44Logo.scale-100", 44, 44, 100),
    ("Square44x44Logo.scale-200", 88, 88, 100),
    // The taskbar and the Start menu, without a coloured square behind.
    ("Square44x44Logo.targetsize-16_altform-unplated", 16, 16, 100),
    ("Square44x44Logo.targetsize-24_altform-unplated", 24, 24, 100),
    ("Square44x44Logo.targetsize-32_altform-unplated", 32, 32, 100),
    ("Square44x44Logo.targetsize-48_altform-unplated", 48, 48, 100),
    ("Square44x44Logo.targetsize-256_altform-unplated", 256, 256, 100),
    ("Square150x150Logo.scale-100", 150, 150, 60),
    ("Square150x150Logo.scale-200", 300, 300, 60),
    ("Wide310x150Logo.scale-100", 310, 150, 60),
    ("Wide310x150Logo.scale-200", 620, 300, 60),
];

/// Below this height, the simpler drawing of the icon is used.
const SMALL: u32 = 48;

/// What Partner Center calls the identity of the product.
struct Identity {
    name: String,
    publisher: String,
    publisher_name: String,
}

impl Identity {
    /// That of the product, or one for tests; `true`: that of the product.
    fn read() -> Result<(Self, bool), String> {
        let read = [
            "NEXORA_STORE_NAME",
            "NEXORA_STORE_PUBLISHER",
            "NEXORA_STORE_PUBLISHER_NAME",
        ]
        .map(tools::publish_var);
        match read {
            [Some(name), Some(publisher), Some(publisher_name)] => Ok((
                Self {
                    name,
                    publisher,
                    publisher_name,
                },
                true,
            )),
            [None, None, None] => Ok((
                Self {
                    name: "NEXORA.Test".into(),
                    publisher: "CN=NEXORA Test".into(),
                    publisher_name: "NEXORA Test".into(),
                },
                false,
            )),
            _ => Err(
                "set NEXORA_STORE_NAME, NEXORA_STORE_PUBLISHER and NEXORA_STORE_PUBLISHER_NAME together"
                    .into(),
            ),
        }
    }
}

/// Builds `nexora.exe` in release, then `target/release/nexora-<version>-x64.msix`
/// and the same files unpacked in `target/release/msix`.
pub fn run() -> Result<(), String> {
    let version = package::version()?;
    let (identity, real) = Identity::read()?;
    package::build()?;
    let release = tools::root().join("target").join("release");
    let out = release.join(format!("nexora-{version}-x64.msix"));
    write(
        &identity,
        &version,
        &release.join("nexora.exe"),
        &release.join("msix"),
        &out,
    )?;
    if !real {
        println!("test identity: the Store refuses this package (set NEXORA_STORE_*)");
    }
    println!("{}", out.display());
    Ok(())
}

/// Puts the files of the package in `folder`, emptied first, then in `out`.
fn write(identity: &Identity, version: &str, exe: &Path, folder: &Path, out: &Path) -> Result<(), String> {
    let error = |e: std::io::Error| format!("{}: {e}", folder.display());
    if folder.exists() {
        std::fs::remove_dir_all(folder).map_err(error)?;
    }
    let images = folder.join("Assets");
    std::fs::create_dir_all(&images).map_err(error)?;
    std::fs::copy(exe, folder.join("nexora.exe")).map_err(error)?;
    let root = tools::root();
    for name in ["LICENSE", "THIRD_PARTY_NOTICES.md"] {
        std::fs::copy(root.join(name), folder.join(name)).map_err(error)?;
    }
    let resources = root.join("crates").join("nexora-app").join("resources");
    let [large, small] = ["appicon.svg", "appicon-small.svg"].map(|name| {
        let data = std::fs::read(resources.join(name)).map_err(|e| format!("{name}: {e}"))?;
        usvg::Tree::from_data(&data, &usvg::Options::default()).map_err(|e| format!("{name}: {e}"))
    });
    let (large, small) = (large?, small?);
    for (name, width, height, part) in IMAGES {
        let icon = height * part / 100;
        let tree = if icon < SMALL { &small } else { &large };
        let png = draw(tree, width, height, icon)?;
        std::fs::write(images.join(format!("{name}.png")), png).map_err(error)?;
    }
    for (language, description) in DESCRIPTIONS {
        let strings = folder.join("Strings").join(language);
        std::fs::create_dir_all(&strings).map_err(error)?;
        std::fs::write(strings.join("Resources.resw"), texts(description)).map_err(error)?;
    }
    let manifest = folder.join("AppxManifest.xml");
    std::fs::write(&manifest, self::manifest(identity, &store_version(version)?)).map_err(error)?;

    // The index of the images and the texts by language and scale.
    let config = folder.with_extension("priconfig.xml");
    let (config, folder_name) = (path(&config), path(folder));
    let makepri = sdk_tool("makepri.exe")?;
    quiet(
        &makepri,
        &["createconfig", "/cf", &config, "/dq", DESCRIPTIONS[0].0, "/o"],
    )?;
    one_index(Path::new(&config))?;
    let made = quiet(
        &makepri,
        &[
            "new",
            "/pr",
            &folder_name,
            "/cf",
            &config,
            "/mn",
            &path(&manifest),
            "/of",
            &path(&folder.join("resources.pri")),
            "/o",
        ],
    );
    let _ = std::fs::remove_file(&config);
    made?;
    // They are in the index now.
    std::fs::remove_dir_all(folder.join("Strings")).map_err(error)?;
    // Checks the manifest too.
    quiet(
        &sdk_tool("makeappx.exe")?,
        &["pack", "/d", &folder_name, "/p", &path(out), "/o"],
    )
}

/// Keeps every language and scale in one index: by default some go to
/// packages of their own, that are not made here.
fn one_index(config: &Path) -> Result<(), String> {
    let error = |e: std::io::Error| format!("{}: {e}", config.display());
    let text = std::fs::read_to_string(config).map_err(error)?;
    let (Some(start), Some(end)) = (text.find("<packaging>"), text.find("</packaging>")) else {
        return Ok(());
    };
    let text = format!("{}{}", &text[..start], &text[end + "</packaging>".len()..]);
    std::fs::write(config, text).map_err(error)
}

fn path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Runs a tool, whose output only shows when it fails.
fn quiet(program: &Path, args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", program.display()))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{} failed\n{}{}",
        program.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

/// A tool of the newest Windows SDK installed.
fn sdk_tool(name: &str) -> Result<PathBuf, String> {
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut found: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(kits)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let version = e.file_name().to_string_lossy().into_owned();
            let version = version
                .split('.')
                .map(|n| n.parse().ok())
                .collect::<Option<_>>()?;
            Some((version, e.path().join("x64").join(name)))
        })
        .filter(|(_, tool)| tool.is_file())
        .collect();
    found.sort();
    found
        .pop()
        .map(|(_, tool)| tool)
        .ok_or_else(|| format!("{name} not found: install the Windows SDK"))
}

/// The version the Store reads: four numbers, the first never 0 and the
/// last always 0. They grow with the versions of NEXORA, pre-releases too:
/// `0.1.0-alpha.22` → `1.1.22.0`, `1.0.0` → `2.0.999.0`.
fn store_version(text: &str) -> Result<String, String> {
    let v = Version::parse(text)?;
    let rank = match v.pre {
        Some((_, n)) if n >= 300 => return Err(format!("{text}: too many pre-releases for the Store")),
        Some((Stage::Alpha, n)) => n,
        Some((Stage::Beta, n)) => 300 + n,
        Some((Stage::Rc, n)) => 600 + n,
        None => 999,
    };
    let build = v.patch * 1000 + rank;
    if v.major + 1 > 65535 || v.minor > 65535 || build > 65535 {
        return Err(format!("{text}: too large for the Store"));
    }
    Ok(format!("{}.{}.{build}.0", v.major + 1, v.minor))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn texts(description: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<root>\n  \
         <resheader name=\"resmimetype\"><value>text/microsoft-resx</value></resheader>\n  \
         <resheader name=\"version\"><value>2.0</value></resheader>\n  \
         <data name=\"Description\" xml:space=\"preserve\"><value>{}</value></data>\n</root>\n",
        escape(description)
    )
}

/// What Windows knows of the package. The startup task is the one of
/// `nexora_platform::package`; the links are those of the installer.
fn manifest(identity: &Identity, version: &str) -> String {
    let languages = DESCRIPTIONS
        .map(|(language, _)| format!("    <Resource Language=\"{language}\"/>\n"))
        .concat();
    // A package is refused when it declares what Windows runs.
    let types = crate::opens::TYPES
        .iter()
        .filter(|ext| !matches!(**ext, "bat" | "cmd"))
        .map(|ext| format!("              <uap:FileType>.{ext}</uap:FileType>\n"))
        .collect::<Vec<_>>()
        .concat();
    let (name, publisher, publisher_name) = (
        escape(&identity.name),
        escape(&identity.publisher),
        escape(&identity.publisher_name),
    );
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
  xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap uap3 desktop rescap">
  <Identity Name="{name}" Publisher="{publisher}" Version="{version}" ProcessorArchitecture="x64"/>
  <Properties>
    <DisplayName>NEXORA</DisplayName>
    <PublisherDisplayName>{publisher_name}</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="{MIN_WINDOWS}" MaxVersionTested="{TESTED_WINDOWS}"/>
  </Dependencies>
  <Resources>
{languages}  </Resources>
  <Applications>
    <Application Id="NEXORA" Executable="nexora.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="NEXORA" Description="ms-resource:Description" BackgroundColor="transparent"
        Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png">
        <uap:DefaultTile Wide310x150Logo="Assets\Wide310x150Logo.png"/>
      </uap:VisualElements>
      <Extensions>
        <uap3:Extension Category="windows.protocol">
          <uap3:Protocol Name="nexora" Parameters="--open &quot;%1&quot;"/>
        </uap3:Extension>
        <uap3:Extension Category="windows.fileTypeAssociation">
          <uap3:FileTypeAssociation Name="text" Parameters="--file &quot;%1&quot;">
            <uap:SupportedFileTypes>
{types}            </uap:SupportedFileTypes>
          </uap3:FileTypeAssociation>
        </uap3:Extension>
        <desktop:Extension Category="windows.startupTask" Executable="nexora.exe" EntryPoint="Windows.FullTrustApplication">
          <desktop:StartupTask TaskId="NexoraStartup" Enabled="false" DisplayName="NEXORA"/>
        </desktop:Extension>
      </Extensions>
    </Application>
  </Applications>
  <Capabilities>
    <rescap:Capability Name="runFullTrust"/>
  </Capabilities>
</Package>
"#
    )
}

/// `tree` drawn `icon` pixels high in the middle of an empty image (PNG).
fn draw(tree: &usvg::Tree, width: u32, height: u32, icon: u32) -> Result<Vec<u8>, String> {
    let mut image = tiny_skia::Pixmap::new(width, height).ok_or("an empty image")?;
    #[allow(clippy::cast_precision_loss, reason = "a few hundred pixels")]
    let (w, h, side) = (width as f32, height as f32, icon as f32);
    let scale = side / tree.size().height();
    let place = tiny_skia::Transform::from_scale(scale, scale)
        .post_translate((w - tree.size().width() * scale) / 2.0, (h - side) / 2.0);
    resvg::render(tree, place, &mut image.as_mut());
    image.encode_png().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_versions_of_the_store_grow_like_ours() {
        let versions = [
            "0.1.0-alpha.22",
            "0.1.0-alpha.23",
            "0.1.0-beta.1",
            "0.1.0-rc.1",
            "0.1.0",
            "0.1.1-alpha.1",
            "0.1.1",
            "0.2.0-alpha.1",
            "1.0.0-rc.2",
            "1.0.0",
        ];
        let made: Vec<Vec<u32>> = versions
            .iter()
            .map(|v| {
                let text = store_version(v).unwrap();
                text.split('.').map(|n| n.parse().unwrap()).collect()
            })
            .collect();
        assert!(made.is_sorted_by(|a, b| a < b), "{made:?}");
        assert!(made.iter().all(|v| v.len() == 4 && v[0] > 0 && v[3] == 0));
        assert_eq!(store_version("0.1.0-alpha.22").unwrap(), "1.1.22.0");
        assert!(store_version("0.1.66").is_err());
        assert!(store_version("0.1.0-alpha.300").is_err());
    }

    #[test]
    fn the_identity_cannot_break_the_manifest() {
        let identity = Identity {
            name: "A.B".into(),
            publisher: "CN=\"A & B\"".into(),
            publisher_name: "A <B>".into(),
        };
        let text = manifest(&identity, "1.0.0.0");
        assert!(text.contains("Publisher=\"CN=&quot;A &amp; B&quot;\""));
        assert!(text.contains("<PublisherDisplayName>A &lt;B&gt;<"));
    }

    /// With the tools of the Windows SDK, that check the manifest.
    #[test]
    fn the_package_is_made() {
        if sdk_tool("makeappx.exe").is_err() || sdk_tool("makepri.exe").is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("nexora-msix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, folder, out) = (dir.join("a.exe"), dir.join("files"), dir.join("a.msix"));
        std::fs::write(&exe, b"program").unwrap();
        let identity = Identity {
            name: "NEXORA.Test".into(),
            publisher: "CN=NEXORA Test".into(),
            publisher_name: "NEXORA Test".into(),
        };
        let made = write(&identity, "1.2.3-beta.1", &exe, &folder, &out);
        let indexes = std::fs::read_dir(&folder)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "pri"))
            .count();
        let written = indexes == 1 && out.is_file();
        std::fs::remove_dir_all(&dir).unwrap();
        made.unwrap();
        assert!(written);
    }
}
