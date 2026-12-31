//! Scripts as programs: a copy of the `nu` binary that carries a script and the files it uses.
//!
//! `nu --bundle app script.nu` parses the script, collects each file the parser read and adds them
//! to a copy of `nu`. When `nu` starts, it looks for such files in itself and runs them.

use nu_parser::parse;
use nu_protocol::{
    ShellError, VirtualPathId,
    engine::{EngineState, StateWorkingSet, VirtualPath},
    report_parse_error,
    shell_error::{generic::GenericError, io::IoError},
};
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::{Path, PathBuf},
};

/// The name of the section in the binary. Mach-O allows 16 characters.
const SECTION: &str = "__nu_bundle";

/// What a bundled program carries. All paths are relative, with `/` on each system.
pub struct Bundle {
    /// The path of the script in `files`
    script: String,
    files: BTreeMap<String, String>,
    /// The directories in `NU_LIB_DIRS` that a file was found in
    lib_dirs: Vec<String>,
    /// The flags for `nu` that the script was bundled with
    flags: Vec<String>,
    /// The bundled files are below this path. It's the program itself, so that no file on disk can
    /// have the same path.
    root: PathBuf,
}

fn error(title: &str, msg: impl Into<String>) -> ShellError {
    ShellError::Generic(GenericError::new_internal(title.to_owned(), msg.into()))
}

impl Bundle {
    /// The bundle in the running program, if there is one.
    pub fn of_this_program() -> Result<Option<Self>, ShellError> {
        let exe = std::env::current_exe()
            .map_err(|err| IoError::new_internal(err, "Could not find the running program"))?;
        let section = libsui::find_section(SECTION)
            .map_err(|err| IoError::new_internal(err, "Could not read the running program"))?;
        section
            .map(|data| {
                Self::from_bytes(data, exe)
                    .ok_or_else(|| error("Damaged program", "The files in it can't be read"))
            })
            .transpose()
    }

    fn to_bytes(&self) -> Vec<u8> {
        json!({
            "script": self.script,
            "files": self.files,
            "lib_dirs": self.lib_dirs,
            "flags": self.flags,
        })
        .to_string()
        .into_bytes()
    }

    fn from_bytes(data: &[u8], root: PathBuf) -> Option<Self> {
        fn strings(value: &Json) -> Option<Vec<String>> {
            let values = value.as_array()?.iter();
            values.map(|v| v.as_str().map(str::to_owned)).collect()
        }
        let data: Json = serde_json::from_slice(data).ok()?;
        let files = data["files"].as_object()?.iter();
        Some(Self {
            script: data["script"].as_str()?.to_owned(),
            files: files
                .map(|(path, text)| Some((path.clone(), text.as_str()?.to_owned())))
                .collect::<Option<_>>()?,
            lib_dirs: strings(&data["lib_dirs"])?,
            flags: strings(&data["flags"])?,
            root,
        })
    }

    /// The command line for `nu` that runs the script. All `args` are for the script, also ones
    /// that `nu` has too, such as `--help`.
    pub fn command_line(&self, args: impl Iterator<Item = OsString>) -> Vec<OsString> {
        let start = ["nu", "--no-config-file"].map(OsString::from);
        let flags = self.flags.iter().map(OsString::from);
        let script = self.script_path().into_os_string();
        start
            .into_iter()
            .chain(flags)
            .chain([script])
            .chain(args)
            .collect()
    }

    fn path(&self, relative: &str) -> PathBuf {
        let parts = relative.split('/').filter(|part| !part.is_empty());
        self.root.join(parts.collect::<PathBuf>())
    }

    pub fn script_path(&self) -> PathBuf {
        self.path(&self.script)
    }

    pub fn script(&self) -> &str {
        &self.files[&self.script]
    }

    /// The program itself, which takes the place of the script in `$env.CURRENT_FILE`
    pub fn program(&self) -> &Path {
        &self.root
    }

    pub fn lib_dirs(&self) -> Vec<String> {
        let dirs = self.lib_dirs.iter();
        dirs.map(|dir| self.path(dir).to_string_lossy().into_owned())
            .collect()
    }

    /// Let the parser find the files.
    pub fn add_files(&self, working_set: &mut StateWorkingSet) {
        let mut dirs: BTreeMap<PathBuf, Vec<VirtualPathId>> = BTreeMap::new();
        for (path, text) in &self.files {
            let path = self.path(path);
            let name = path.to_string_lossy().into_owned();
            let file = working_set.add_file(&name, text.as_bytes());
            let id = working_set.add_virtual_path(name, VirtualPath::File(file));
            let parents = path.ancestors().skip(1);
            for dir in parents.take_while(|dir| dir.starts_with(&self.root)) {
                dirs.entry(dir.to_owned()).or_default();
            }
            if let Some(dir) = path.parent() {
                dirs.entry(dir.to_owned()).or_default().push(id);
            }
        }
        // A directory sorts before the ones in it, so the last one is complete.
        while let Some((dir, entries)) = dirs.pop_last() {
            let name = dir.to_string_lossy().into_owned();
            let id = working_set.add_virtual_path(name, VirtualPath::Dir(entries));
            if let Some(parent) = dir.parent().and_then(|parent| dirs.get_mut(parent)) {
                parent.push(id);
            }
        }
    }

    /// Collect `script` and each file the parser reads for it.
    fn collect(
        engine_state: &mut EngineState,
        script: &Path,
        lib_dirs: &[PathBuf],
        flags: Vec<String>,
        root: PathBuf,
    ) -> Result<Self, ShellError> {
        let text = std::fs::read(script).map_err(|err| {
            IoError::new_internal_with_path(err, "Could not read the script", script.to_owned())
        })?;
        engine_state.file = Some(script.to_owned());
        let mut working_set = StateWorkingSet::new(engine_state);
        parse(
            &mut working_set,
            Some(&script.to_string_lossy()),
            &text,
            false,
        );
        nu_cli::report_parse_warnings(None, &working_set);
        if let Some(err) = working_set.parse_errors.first() {
            report_parse_error(None, &working_set, err);
            std::process::exit(1);
        }

        let mut files = BTreeMap::new();
        for file in working_set.files() {
            let path = Path::new(&*file.name);
            if path.is_absolute() {
                let text = String::from_utf8(file.content.to_vec())
                    .map_err(|_| error("Can't bundle a file that isn't text", &*file.name))?;
                files.insert(nu_path::expand_path(path, false), text);
            }
        }

        // Keep the layout of the files, so that each finds the others as before.
        let lib_dirs: BTreeSet<_> = lib_dirs
            .iter()
            .filter(|dir| files.keys().any(|file| file.starts_with(dir)))
            .collect();
        let script = nu_path::expand_path(script, false);
        let mut top = script.parent().unwrap_or(&script);
        for path in files.keys().filter_map(|file| file.parent()) {
            top = common_ancestor(top, path)?;
        }
        for dir in &lib_dirs {
            top = common_ancestor(top, dir)?;
        }
        let relative = |path: &Path| {
            let path = path.strip_prefix(top).unwrap_or(path);
            let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
            parts.join("/")
        };
        Ok(Self {
            script: relative(&script),
            lib_dirs: lib_dirs.into_iter().map(|dir| relative(dir)).collect(),
            files: files
                .iter()
                .map(|(path, text)| (relative(path), text.clone()))
                .collect(),
            flags,
            root,
        })
    }

    /// Parse the bundled script the way the program will, and make sure it needs no other file.
    fn check(&self, engine_state: &mut EngineState) -> Result<(), ShellError> {
        let script = self.script_path();
        engine_state.file = Some(script.clone());
        let mut working_set = StateWorkingSet::new(engine_state);
        self.add_files(&mut working_set);
        let lib_dirs = self.lib_dirs();
        crate::set_lib_dirs(&mut working_set, &lib_dirs);
        let name = script.to_string_lossy();
        parse(
            &mut working_set,
            Some(&name),
            self.script().as_bytes(),
            false,
        );
        if let Some(err) = working_set.parse_errors.first() {
            report_parse_error(None, &working_set, err);
            std::process::exit(1);
        }
        let on_disk = working_set.files().find(|file| {
            let path = Path::new(&*file.name);
            path.is_absolute() && !path.starts_with(&self.root)
        });
        match on_disk {
            None => Ok(()),
            Some(file) => Err(error(
                "Can't bundle a file with a fixed path",
                format!(
                    "The script uses {} by its full path, which can be missing on other computers. Use a path relative to the script.",
                    file.name
                ),
            )),
        }
    }
}

fn common_ancestor<'a>(one: &'a Path, two: &Path) -> Result<&'a Path, ShellError> {
    one.ancestors()
        .find(|dir| two.starts_with(dir))
        .ok_or_else(|| {
            let msg = format!("{} and {}", one.display(), two.display());
            error("Can't bundle files from different drives", msg)
        })
}

/// Write a copy of `nu` to `output` that runs `script`.
pub fn create(
    engine_state: &mut EngineState,
    script: &Path,
    output: &Path,
    nu: Option<&Path>,
    lib_dirs: &[PathBuf],
    flags: Vec<String>,
) -> Result<(), ShellError> {
    let nu = match nu {
        Some(path) => path.to_owned(),
        None => std::env::current_exe()
            .map_err(|err| IoError::new_internal(err, "Could not find the running program"))?,
    };
    let bundle = Bundle::collect(engine_state, script, lib_dirs, flags, output.to_owned())?;
    bundle.check(engine_state)?;

    let binary = std::fs::read(&nu)
        .map_err(|err| IoError::new_internal_with_path(err, "Could not read nu", nu.clone()))?;
    let mut program = Vec::with_capacity(binary.len());
    let data = bundle.to_bytes();
    let written = if libsui::utils::is_elf(&binary) {
        libsui::Elf::new(&binary).append(SECTION, &data, &mut program)
    } else if libsui::utils::is_macho(&binary) {
        // Changing the binary breaks its signature, and macOS doesn't run it without one.
        libsui::Macho::from(binary)
            .and_then(|macho| macho.write_section(SECTION, data))
            .and_then(|macho| macho.build_and_sign(&mut program))
    } else if libsui::utils::is_pe(&binary) {
        libsui::PortableExecutable::from(&binary)
            .and_then(|pe| pe.write_resource(SECTION, data))
            .and_then(|pe| pe.build(&mut program))
    } else {
        return Err(error("Not a program", nu.display().to_string()));
    };
    written.map_err(|err| error("Could not add the script to nu", err.to_string()))?;

    // A new file, since the old one can be running.
    let write = || {
        if output.exists() {
            std::fs::remove_file(output)?;
        }
        std::fs::write(output, &program)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(output, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    };
    write().map_err(|err: std::io::Error| {
        IoError::new_internal_with_path(err, "Could not write the program", output.to_owned())
    })?;
    for path in bundle.files.keys() {
        println!("{path}");
    }
    Ok(())
}
