//! `cargo xtask package --msi`: a package of Windows Installer, for the
//! computers managed by an organisation. It installs the same program in the
//! same folder as the NSIS installer of the computer, which it refuses to
//! cover; NEXORA then never updates itself, the organisation does.
//!
//! The tables are those of the documentation of Windows Installer. The only
//! dialogs are its own, translated by Windows.

use std::fs::File;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use msi::{Category, Column, ColumnBuilder, Insert, LanguageId, Package, PackageType, Value};
use uuid::Uuid;

use crate::{package, tools};

/// What is installed: NEXORA, or the product of the tests beside it.
struct Product {
    /// Shown by Windows; also the name of the folder.
    name: &'static str,
    /// The scheme of its links.
    scheme: &'static str,
    /// Every version of the product shares it. Never changes.
    family: Uuid,
    /// For the user only, without administrator rights.
    user: bool,
}

/// NEXORA, for every user of the computer.
const NEXORA: Product = Product {
    name: "NEXORA",
    scheme: "nexora",
    family: Uuid::from_u128(0x3f0c_7a52_6d1e_4b8a_9c35_e1a7_0b64_d29f),
    user: false,
};

/// The product of `cargo xtask installer-test`.
const TEST: Product = Product {
    name: "NEXORA MSI Test",
    scheme: "nexora-msi-test",
    family: Uuid::from_u128(0x8b1d_45e6_f207_4c93_a6d8_527e_9f30_c14b),
    user: true,
};

/// NEXORA among the applications of "Open with", as the NSIS installer
/// writes it: key, name and value.
fn opens(product: &Product) -> Vec<(String, String, String)> {
    let id = files_id(product.scheme);
    let command = "\"[#App]\" --file \"%1\"";
    let capabilities = format!(r"Software\{}\Capabilities", product.name);
    let class = format!(r"Software\Classes\{id}");
    let folder = format!(r"Software\Classes\Directory\shell\{}", product.scheme);
    let row = |key: String, name: &str, value: &str| (key, name.to_string(), value.to_string());
    let mut rows = vec![
        row(class.clone(), "", "Text file"),
        row(format!(r"{class}\DefaultIcon"), "", "[#App],0"),
        row(format!(r"{class}\shell\open\command"), "", command),
        row(capabilities.clone(), "ApplicationName", product.name),
        row(
            capabilities.clone(),
            "ApplicationDescription",
            "Code and text editor",
        ),
        row(
            r"Software\RegisteredApplications".into(),
            product.name,
            &capabilities,
        ),
        row(folder.clone(), "", &format!("Open with {}", product.name)),
        row(folder.clone(), "Icon", "[#App],0"),
        row(format!(r"{folder}\command"), "", command),
    ];
    for ext in crate::opens::TYPES {
        rows.push(row(format!(r"Software\Classes\.{ext}\OpenWithProgids"), &id, ""));
        rows.push(row(
            format!(r"{capabilities}\FileAssociations"),
            &format!(".{ext}"),
            &id,
        ));
    }
    rows
}

/// The class of the files opened with the product of the links `scheme`.
pub fn files_id(scheme: &str) -> String {
    format!("{scheme}.file")
}

const EXE: &str = "nexora.exe";
/// The uninstall key of the NSIS installer (`build/windows/nexora.nsi`).
const NSIS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXORANEXORA";
/// The package has no dialog of its own to translate: both languages.
const NSIS_FOUND: &str = "NEXORA is already installed with its own installer. Uninstall it first: your data is kept. / \
     NEXORA est déjà installé avec son propre installateur. Désinstallez-le d’abord : vos données sont gardées.";

/// Builds `nexora.exe` in release, then `target/release/nexora-<version>-x64.msi`.
pub fn run() -> Result<(), String> {
    let version = package::version()?;
    package::build()?;
    let release = tools::root().join("target").join("release");
    let exe = release.join(EXE);
    package::sign(&exe)?;
    let out = release.join(format!("nexora-{version}-x64.msi"));
    write(&NEXORA, &version, &exe, &out)?;
    package::sign(&out)?;
    println!("{}", out.display());
    Ok(())
}

/// The package `out` of the test product.
pub fn write_test(version: &str, exe: &Path, out: &Path) -> Result<(), String> {
    write(&TEST, version, exe, out)
}

/// Writes the package `out` of the program `exe`.
///
/// # Errors
///
/// A file cannot be read or written.
fn write(product: &Product, version: &str, exe: &Path, out: &Path) -> Result<(), String> {
    let root = tools::root();
    let files = [
        ("App", EXE, EXE.to_string(), exe.to_path_buf()),
        ("License", "LICENSE", "LICENSE".into(), root.join("LICENSE")),
        (
            "Notices",
            "THIRDP~1.MD",
            "THIRDP~1.MD|THIRD_PARTY_NOTICES.md".into(),
            root.join("THIRD_PARTY_NOTICES.md"),
        ),
    ];
    let mut contents = Vec::new();
    for (id, _, name, path) in files {
        let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        contents.push((id, name, data));
    }
    let icon = root.join("crates/nexora-app/resources/icon.ico");
    let icon = std::fs::read(&icon).map_err(|e| format!("{}: {e}", icon.display()))?;
    build(product, version, &contents, &icon, out).map_err(|e| format!("{}: {e}", out.display()))
}

/// An identifier that only depends on `parts`: the same sources give the
/// same product.
fn identifier(parts: &[&[u8]]) -> Uuid {
    let half = |seed: u64| {
        parts.iter().fold(seed, |hash, part| {
            let hash = (hash ^ part.len() as u64).wrapping_mul(0x0100_0000_01b3);
            part.iter()
                .fold(hash, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
        })
    };
    uuid::Builder::from_custom_bytes(
        (u128::from(half(0xcbf2_9ce4_8422_2325)) << 64 | u128::from(half(0x6c62_272e_07bb_0142)))
            .to_be_bytes(),
    )
    .into_uuid()
}

fn guid(id: Uuid) -> String {
    id.braced().to_string().to_uppercase()
}

/// The files in a cabinet, named by the key of their row.
fn cabinet(files: &[(&str, String, Vec<u8>)]) -> std::io::Result<Vec<u8>> {
    let mut builder = cab::CabinetBuilder::new();
    let folder = builder.add_folder(cab::CompressionType::MsZip);
    for (id, _, _) in files {
        folder.add_file(*id);
    }
    let mut writer = builder.build(Cursor::new(Vec::new()))?;
    for (_, _, data) in files {
        let mut file = writer
            .next_file()?
            .ok_or_else(|| std::io::Error::other("a file missing from the cabinet"))?;
        file.write_all(data)?;
    }
    Ok(writer.finish()?.into_inner())
}

type Row = Vec<Value>;

fn text(name: &str) -> ColumnBuilder {
    Column::build(name)
}

/// A key: an identifier.
fn key(name: &str) -> Column {
    text(name).primary_key().id_string(72)
}

fn size(data: &[u8]) -> std::io::Result<Value> {
    i32::try_from(data.len())
        .map(Value::from)
        .map_err(|_| std::io::Error::other("a file of more than 2 GB"))
}

#[allow(clippy::too_many_lines, reason = "one block per table")]
fn build(
    product: &Product,
    version: &str,
    files: &[(&str, String, Vec<u8>)],
    icon: &[u8],
    out: &Path,
) -> std::io::Result<()> {
    let numeric = package::numeric(version);
    let mut hashed: Vec<&[u8]> = vec![product.name.as_bytes(), version.as_bytes()];
    let product_code = identifier(&hashed);
    hashed.extend(files.iter().map(|(_, _, data)| data.as_slice()));
    let package_code = identifier(&hashed);
    let english = LanguageId::from_tag("en-US");

    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(out)?;
    let mut package = Package::create(PackageType::Installer, file)?;
    package.set_database_codepage(msi::CodePage::Utf8);
    let info = package.summary_info_mut();
    info.set_codepage(msi::CodePage::Utf8);
    info.set_title("Installation Database");
    info.set_subject(product.name);
    info.set_author("NEXORA");
    info.set_arch("x64");
    info.set_languages(&[english]);
    info.set_uuid(package_code);
    info.set_creating_application("cargo xtask package --msi");
    // Windows Installer 5; long names, compressed files, and no elevation
    // when it is for the user only.
    info.set_page_count(500);
    info.set_word_count(if product.user { 2 | 8 } else { 2 });

    let mut table = |name: &str, columns: Vec<Column>, rows: Vec<Row>| {
        package.create_table(name, columns)?;
        package.insert_rows(Insert::into(name).rows(rows))
    };
    let mut properties: Vec<(&str, String)> = vec![
        ("ProductName", product.name.into()),
        ("ProductVersion", numeric.into()),
        ("ProductCode", guid(product_code)),
        ("UpgradeCode", guid(product.family)),
        ("ProductLanguage", "1033".into()),
        ("Manufacturer", "NEXORA".into()),
        ("ARPPRODUCTICON", "icon.ico".into()),
        ("ARPNOMODIFY", "1".into()),
        ("ARPNOREPAIR", "1".into()),
        ("SecureCustomProperties", "NSISFOUND;OLDERFOUND;NEWERFOUND".into()),
    ];
    if !product.user {
        properties.push(("ALLUSERS", "1".into()));
    }
    table(
        "Property",
        vec![key("Property"), text("Value").localizable().text_string(0)],
        properties
            .into_iter()
            .map(|(k, v)| vec![k.into(), v.into()])
            .collect(),
    )?;

    let programs = if product.user {
        "LocalAppDataFolder"
    } else {
        "ProgramFiles64Folder"
    };
    let folder = |id: &str, parent: Value, name: &str| vec![id.into(), parent, name.into()];
    table(
        "Directory",
        vec![
            key("Directory"),
            text("Directory_Parent").nullable().id_string(72),
            text("DefaultDir")
                .localizable()
                .category(Category::DefaultDir)
                .string(255),
        ],
        vec![
            folder("TARGETDIR", Value::Null, "SourceDir"),
            folder(programs, "TARGETDIR".into(), "."),
            folder("ProgramMenuFolder", "TARGETDIR".into(), "."),
            folder("COMPANYDIR", programs.into(), &long_name(product.name)),
            folder("INSTALLDIR", "COMPANYDIR".into(), &long_name(product.name)),
        ],
    )?;

    // The registry entry is what tells a per-user component is installed.
    table(
        "Component",
        vec![
            key("Component"),
            text("ComponentId").nullable().category(Category::Guid).string(38),
            text("Directory_").id_string(72),
            text("Attributes").int16(),
            text("Condition")
                .nullable()
                .category(Category::Condition)
                .string(255),
            text("KeyPath").nullable().id_string(72),
        ],
        vec![vec![
            "Main".into(),
            guid(identifier(&[product.name.as_bytes(), b"component"])).into(),
            "INSTALLDIR".into(),
            // 64-bit; its key is a registry value.
            (256 | 4).into(),
            Value::Null,
            "Command".into(),
        ]],
    )?;
    table(
        "Feature",
        vec![
            text("Feature").primary_key().id_string(38),
            text("Feature_Parent").nullable().id_string(38),
            text("Title").nullable().localizable().text_string(64),
            text("Description").nullable().localizable().text_string(255),
            text("Display").nullable().int16(),
            text("Level").int16(),
            text("Directory_").nullable().id_string(72),
            text("Attributes").int16(),
        ],
        vec![vec![
            "Main".into(),
            Value::Null,
            product.name.into(),
            Value::Null,
            1.into(),
            1.into(),
            "INSTALLDIR".into(),
            0.into(),
        ]],
    )?;
    table(
        "FeatureComponents",
        vec![text("Feature_").primary_key().id_string(38), key("Component_")],
        vec![vec!["Main".into(), "Main".into()]],
    )?;
    let mut rows = Vec::new();
    for (number, (id, name, data)) in (1_i32..).zip(files) {
        rows.push(vec![
            (*id).into(),
            "Main".into(),
            name.as_str().into(),
            size(data)?,
            Value::Null,
            Value::Null,
            512.into(), // vital
            number.into(),
        ]);
    }
    let last = i32::try_from(rows.len()).unwrap_or(i32::MAX);
    table(
        "File",
        vec![
            key("File"),
            text("Component_").id_string(72),
            text("FileName")
                .localizable()
                .category(Category::Filename)
                .string(255),
            text("FileSize").int32(),
            text("Version").nullable().category(Category::Version).string(72),
            text("Language")
                .nullable()
                .category(Category::Language)
                .string(20),
            text("Attributes").nullable().int16(),
            text("Sequence").int16(),
        ],
        rows,
    )?;
    table(
        "Media",
        vec![
            text("DiskId").primary_key().int16(),
            text("LastSequence").int16(),
            text("DiskPrompt").nullable().localizable().text_string(64),
            text("Cabinet").nullable().category(Category::Cabinet).string(255),
            text("VolumeLabel").nullable().text_string(32),
            text("Source").nullable().category(Category::Property).string(72),
        ],
        vec![vec![
            1.into(),
            last.into(),
            Value::Null,
            "#app.cab".into(),
            Value::Null,
            Value::Null,
        ]],
    )?;

    // HKCU for the user, HKLM for the computer.
    let hive = if product.user { 1 } else { 2 };
    let links = format!(r"Software\Classes\{}", product.scheme);
    let value = |id: &str, key: String, name: Value, value: String| {
        vec![
            id.into(),
            hive.into(),
            key.into(),
            name,
            value.into(),
            "Main".into(),
        ]
    };
    let mut opens = opens(product);
    let mut values = Vec::new();
    for (index, (key, name, text)) in opens.drain(..).enumerate() {
        let name = if name.is_empty() { Value::Null } else { name.into() };
        values.push(value(&format!("Open{index}"), key, name, text));
    }
    table(
        "Registry",
        vec![
            key("Registry"),
            text("Root").int16(),
            text("Key").localizable().category(Category::RegPath).string(255),
            text("Name").nullable().localizable().formatted_string(255),
            text("Value").nullable().localizable().formatted_string(0),
            text("Component_").id_string(72),
        ],
        [
            value(
                "Scheme",
                links.clone(),
                Value::Null,
                format!("URL:{}", product.name),
            ),
            value("Protocol", links.clone(), "URL Protocol".into(), String::new()),
            value(
                "Icon",
                format!(r"{links}\DefaultIcon"),
                Value::Null,
                "[#App],0".into(),
            ),
            // Nothing after --open is an option: see `links.rs`.
            value(
                "Command",
                format!(r"{links}\shell\open\command"),
                Value::Null,
                "\"[#App]\" --open \"%1\"".into(),
            ),
        ]
        .into_iter()
        .chain(values)
        .collect(),
    )?;
    table(
        "Shortcut",
        vec![
            key("Shortcut"),
            text("Directory_").id_string(72),
            text("Name")
                .localizable()
                .category(Category::Filename)
                .string(128),
            text("Component_").id_string(72),
            text("Target").category(Category::Shortcut).string(72),
            text("Arguments").nullable().formatted_string(255),
            text("Description").nullable().localizable().text_string(255),
            text("Hotkey").nullable().int16(),
            text("Icon_").nullable().id_string(72),
            text("IconIndex").nullable().int16(),
            text("ShowCmd").nullable().int16(),
            text("WkDir").nullable().id_string(72),
        ],
        vec![vec![
            "Menu".into(),
            "ProgramMenuFolder".into(),
            long_name(product.name).into(),
            "Main".into(),
            "[#App]".into(),
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
            "INSTALLDIR".into(),
        ]],
    )?;
    if product.user {
        // Folders of the user are only removed when asked.
        let folder = |id: &str| {
            vec![
                Value::from(id),
                "Main".into(),
                Value::Null,
                id.into(),
                2.into(), // when it is uninstalled
            ]
        };
        table(
            "RemoveFile",
            vec![
                key("FileKey"),
                text("Component_").id_string(72),
                text("FileName")
                    .nullable()
                    .localizable()
                    .category(Category::WildCardFilename)
                    .string(255),
                text("DirProperty").id_string(72),
                text("InstallMode").int16(),
            ],
            vec![folder("INSTALLDIR"), folder("COMPANYDIR")],
        )?;
    }

    // Older versions, and the same number (a prerelease): replaced. A newer
    // one: refused.
    let upgrade = |min: Value, max: Value, attributes: i32, property: &str| {
        vec![
            guid(product.family).into(),
            min,
            max,
            Value::Null,
            attributes.into(),
            Value::Null,
            property.into(),
        ]
    };
    table(
        "Upgrade",
        vec![
            text("UpgradeCode")
                .primary_key()
                .category(Category::Guid)
                .string(38),
            text("VersionMin").primary_key().nullable().text_string(20),
            text("VersionMax").primary_key().nullable().text_string(20),
            text("Language").primary_key().nullable().text_string(255),
            text("Attributes").primary_key().int32(),
            text("Remove").nullable().formatted_string(255),
            text("ActionProperty").id_string(72),
        ],
        vec![
            upgrade("0.0.0".into(), numeric.into(), 256 | 512, "OLDERFOUND"),
            upgrade(numeric.into(), Value::Null, 2, "NEWERFOUND"),
        ],
    )?;
    let mut conditions = vec![vec![
        "Installed OR NOT NEWERFOUND".into(),
        "A newer version is already installed. / Une version plus récente est déjà installée.".into(),
    ]];
    if !product.user {
        table(
            "AppSearch",
            vec![key("Property"), key("Signature_")],
            vec![vec!["NSISFOUND".into(), "Nsis".into()]],
        )?;
        table(
            "RegLocator",
            vec![
                key("Signature_"),
                text("Root").int16(),
                text("Key").category(Category::RegPath).string(255),
                text("Name").nullable().formatted_string(255),
                text("Type").nullable().int16(),
            ],
            vec![vec![
                "Nsis".into(),
                2.into(),
                NSIS_KEY.into(),
                "InstallLocation".into(),
                (2 | 16).into(), // the value itself, 64-bit
            ]],
        )?;
        conditions.push(vec!["Installed OR NOT NSISFOUND".into(), NSIS_FOUND.into()]);
    }
    table(
        "LaunchCondition",
        vec![
            text("Condition")
                .primary_key()
                .category(Category::Condition)
                .string(255),
            text("Description").localizable().formatted_string(255),
        ],
        conditions,
    )?;
    table(
        "Icon",
        vec![key("Name"), text("Data").binary()],
        vec![vec!["icon.ico".into(), Value::Binary]],
    )?;

    for (name, actions) in SEQUENCES {
        let rows = actions
            .iter()
            .filter(|(action, _)| product.user || *action != "RemoveFolders")
            .map(|(action, at)| vec![(*action).into(), Value::Null, (*at).into()])
            .collect();
        table(
            name,
            vec![
                key("Action"),
                text("Condition")
                    .nullable()
                    .category(Category::Condition)
                    .string(255),
                text("Sequence").nullable().int16(),
            ],
            rows,
        )?;
    }

    package.write_stream("Icon.icon.ico")?.write_all(icon)?;
    package.write_stream("app.cab")?.write_all(&cabinet(files)?)?;
    package.flush()
}

/// `name` as Windows Installer wants it: a short name too when needed.
fn long_name(name: &str) -> String {
    if name.len() <= 8 && !name.contains(' ') {
        return name.to_string();
    }
    let short: String = name.chars().filter(char::is_ascii_alphanumeric).take(6).collect();
    format!("{short}~1|{name}")
}

/// The standard actions, in the order Windows Installer recommends.
const SEQUENCES: [(&str, &[(&str, i32)]); 4] = [
    (
        "InstallExecuteSequence",
        &[
            ("FindRelatedProducts", 25),
            ("AppSearch", 50),
            ("LaunchConditions", 100),
            ("ValidateProductID", 700),
            ("CostInitialize", 800),
            ("FileCost", 900),
            ("CostFinalize", 1000),
            ("MigrateFeatureStates", 1200),
            ("InstallValidate", 1400),
            ("InstallInitialize", 1500),
            ("RemoveExistingProducts", 1501),
            ("ProcessComponents", 1600),
            ("UnpublishFeatures", 1800),
            ("RemoveRegistryValues", 2600),
            ("RemoveShortcuts", 3200),
            ("RemoveFiles", 3500),
            ("InstallFiles", 4000),
            ("CreateShortcuts", 4500),
            ("WriteRegistryValues", 5000),
            ("RegisterUser", 6000),
            ("RegisterProduct", 6100),
            ("PublishFeatures", 6300),
            ("PublishProduct", 6400),
            ("InstallFinalize", 6600),
        ],
    ),
    (
        "InstallUISequence",
        &[
            ("FindRelatedProducts", 25),
            ("AppSearch", 50),
            ("LaunchConditions", 100),
            ("ValidateProductID", 700),
            ("CostInitialize", 800),
            ("FileCost", 900),
            ("CostFinalize", 1000),
            ("MigrateFeatureStates", 1200),
            ("ExecuteAction", 1300),
        ],
    ),
    (
        "AdminExecuteSequence",
        &[
            ("CostInitialize", 800),
            ("FileCost", 900),
            ("CostFinalize", 1000),
            ("InstallValidate", 1400),
            ("InstallInitialize", 1500),
            ("InstallAdminPackage", 3900),
            ("InstallFiles", 4000),
            ("InstallFinalize", 6600),
        ],
    ),
    (
        "AdminUISequence",
        &[
            ("CostInitialize", 800),
            ("FileCost", 900),
            ("CostFinalize", 1000),
            ("ExecuteAction", 1300),
        ],
    ),
];

/// The folder of the test product.
pub fn test_folder() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local).join(TEST.name))
}

/// The scheme of the links of the test product.
pub fn test_scheme() -> &'static str {
    TEST.scheme
}

/// The product code of `version` of the test product.
pub fn test_code(version: &str) -> String {
    guid(identifier(&[TEST.name.as_bytes(), version.as_bytes()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_package_reads_back() {
        let dir = std::env::temp_dir().join(format!("nexora-msi-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (exe, out) = (dir.join("a.exe"), dir.join("a.msi"));
        std::fs::write(&exe, b"program").unwrap();
        write(&NEXORA, "1.2.3-beta.1", &exe, &out).unwrap();
        let mut package = Package::open(File::open(&out).unwrap()).unwrap();
        let value = |package: &mut Package<File>, name: &str| {
            let query =
                msi::Select::table("Property").with(msi::Expr::col("Property").eq(msi::Expr::string(name)));
            package
                .select_rows(query)
                .unwrap()
                .next()
                .map(|r| r["Value"].to_string())
        };
        assert_eq!(value(&mut package, "ProductVersion").unwrap(), "\"1.2.3\"");
        assert!(value(&mut package, "ALLUSERS").is_some());
        assert!(package.has_table("AppSearch"));
        let mut cabinet = cab::Cabinet::new(package.read_stream("app.cab").unwrap()).unwrap();
        let mut data = Vec::new();
        std::io::copy(&mut cabinet.read_file("App").unwrap(), &mut data).unwrap();
        assert_eq!(data, b"program");
        drop(cabinet);
        drop(package);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_version_is_a_product_and_the_family_stays() {
        assert_eq!(test_code("1.0.0"), test_code("1.0.0"));
        assert_ne!(test_code("1.0.0"), test_code("1.0.0-beta.1"));
        assert_eq!(long_name("NEXORA"), "NEXORA");
        assert_eq!(long_name("NEXORA MSI Test"), "NEXORA~1|NEXORA MSI Test");
    }
}
