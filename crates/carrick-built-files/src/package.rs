//! A build that gives the same bytes on every machine of the same kind.
use carrick_wire::wrong;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

/// What may come from the machine: where things are, how to reach the internet, and how many jobs may run. Everything else stays outside,
/// such as somebody's flags, profiles or a wrapper around the compiler.
const MAY_COME: [&str; 24] = [
    "PATH",
    "HOME",
    "TMPDIR",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "RUSTUP_AUTO_INSTALL",
    "CARGO_BUILD_JOBS",
    "CARGO_NET_OFFLINE",
    "CARGO_NET_GIT_FETCH_WITH_CLI",
    "CARGO_HTTP_PROXY",
    "CARGO_HTTP_CAINFO",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "SSH_AUTH_SOCK",
    "GIT_SSH_COMMAND",
    "http_proxy",
    "https_proxy",
    "HTTPS_PROXY",
    "all_proxy",
    "ALL_PROXY",
    "no_proxy",
    "NO_PROXY",
    "TERM",
    "USER",
];

/// A package of Cargo's, and how it's built.
#[derive(Debug)]
pub struct Package<'a> {
    /// The folder with its `Cargo.toml`.
    pub folder: &'a Path,
    /// For which kind of machine, as the compiler calls it.
    pub target: &'a str,
    /// The name of its profile.
    pub profile: &'a str,
    /// Flags for the compiler. Nobody else's are added.
    pub flags: &'a [&'a str],
    /// The `rust-toolchain.toml` that names the compiler.
    pub toolchain: &'a Path,
    /// Cargo's folder for what it builds.
    pub into: &'a Path,
}
impl Package<'_> {
    /// Builds it, and gives back this file of it.
    pub fn build(&self, file: &str) -> Result<Vec<u8>, String> {
        let its_folder = fs::canonicalize(self.folder)
            .map_err(|why| format!("{}: {why}", self.folder.display()))?;
        fs::create_dir_all(self.into).map_err(|why| format!("{}: {why}", self.into.display()))?;
        let into =
            fs::canonicalize(self.into).map_err(|why| format!("{}: {why}", self.into.display()))?;
        let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        if !wrong!(TheirWrapperGetsIn) {
            only_what_may_come(&mut cargo)
        }
        // Cargo reads the config of each folder above the one that it starts in. So that is one with nothing above it.
        let top = its_folder.ancestors().last().unwrap_or(&its_folder);
        self.nobody_else_says(top)?;
        let built = cargo
            .current_dir(top)
            .env("RUSTUP_TOOLCHAIN", toolchain(self.toolchain)?)
            .env("CARGO_INCREMENTAL", "0")
            .env("CARGO_ENCODED_RUSTFLAGS", self.flags.join("\u{1f}"))
            .args(["build", "--quiet", "--locked"])
            .args(["--profile", self.profile, "--target", self.target])
            .arg("--manifest-path")
            .arg(its_folder.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&into)
            .output()
            .map_err(|why| format!("can't start cargo: {why}"))?;
        if !built.status.success() {
            let said = String::from_utf8_lossy(&built.stderr);
            return Err(format!("{file} can't be built:\n{said}"));
        }
        let made = into.join(self.target).join(self.profile).join(file);
        fs::read(&made).map_err(|why| format!("no {}: {why}", made.display()))
    }
    /// Cargo always reads the config in its home, and nothing on the command line takes back what stands there. So it mustn't say anything that
    /// changes a file. An empty `rustc-workspace-wrapper` isn't the same as none: its name goes into Cargo's hashes. A plain `rustc-wrapper` doesn't,
    /// so that one may stay.
    fn nobody_else_says(&self, top: &Path) -> Result<(), String> {
        let home = env::var_os("CARGO_HOME").map(PathBuf::from);
        let home = home.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".cargo")));
        for folder in home.into_iter().chain([top.join(".cargo")]) {
            for name in ["config.toml", "config"] {
                let path = folder.join(name);
                let Ok(text) = fs::read_to_string(&path) else {
                    continue;
                };
                if let Some(word) = says(&text, self.target) {
                    return Err(format!(
                        "{} says something about `{word}`, and that can change the files. Take it out for this build, or give Cargo another home.",
                        path.display()
                    ));
                }
            }
        }
        Ok(())
    }
}
fn only_what_may_come(command: &mut Command) {
    let may_come = MAY_COME.iter();
    command.env_clear();
    command.envs(may_come.filter_map(|one| Some((one, env::var_os(one)?))));
}

/// Whether the compiler that this `rust-toolchain.toml` names can build for this kind of machine. Ask once before many builds, or each of them says the
/// same in its own words.
pub fn has_target(target: &str, file: &Path) -> Result<(), String> {
    let mut rustc = Command::new("rustc");
    only_what_may_come(&mut rustc);
    let asked = rustc
        .current_dir("/")
        .env("RUSTUP_TOOLCHAIN", toolchain(file)?)
        .args(["--print", "target-libdir", "--target", target])
        .output()
        .map_err(|why| format!("can't start rustc: {why}"))?;
    let said = String::from_utf8_lossy(&asked.stdout);
    let is_there = asked.status.success() && Path::new(said.trim()).is_dir();
    if is_there || wrong!(NobodyLooksForTheTarget) {
        return Ok(());
    }
    let compiler = channel(file)?;
    let why = String::from_utf8_lossy(&asked.stderr);
    Err(format!(
        "The compiler {compiler} has no part for {target}. Run: rustup target add --toolchain {compiler} {target}\n{why}"
    ))
}
/// What in this config can change a file.
fn says<'a>(config: &str, target: &'a str) -> Option<&'a str> {
    let mut lines = config
        .lines()
        .map(|line| line.split('#').next().unwrap_or(line));
    lines.find_map(|line| {
        let words = ["rustc-workspace-wrapper", "profile", target];
        words.into_iter().find(|word| line.contains(word))
    })
}
/// The compiler that this file names, whatever somebody has chosen for this folder. With its full name, which rustup gives to everything that it
/// starts, Cargo remembers what the compiler said of itself. Without, it asks anew each time, and that takes far longer than to see that a file is ready.
fn toolchain(file: &Path) -> Result<String, String> {
    let named = channel(file)?;
    let full = env::var("RUSTUP_TOOLCHAIN").ok();
    let full = full.filter(|its| {
        its.strip_prefix(&named)
            .is_some_and(|rest| rest.starts_with('-'))
    });
    Ok(full.unwrap_or(named))
}
/// Which compiler this file names.
fn channel(file: &Path) -> Result<String, String> {
    let text = fs::read_to_string(file).map_err(|why| format!("{}: {why}", file.display()))?;
    let its = text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "channel").then(|| value.trim().trim_matches('"').to_owned())
    });
    its.ok_or_else(|| format!("{} names no compiler", file.display()))
}

#[cfg(test)]
mod tests {
    use super::says;

    #[test]
    fn a_config_that_can_change_a_file_is_found() {
        const TARGET: &str = "some-target";
        for (config, word) in [
            ("[build]\njobs = 4\n", None),
            ("# no profile here\n[net]\nretry = 1\n", None),
            ("[profile.release]\ndebug = 1\n", Some("profile")),
            (
                "build.rustc-workspace-wrapper = \"x\"",
                Some("rustc-workspace-wrapper"),
            ),
            ("[target.some-target]\nlinker = \"x\"\n", Some(TARGET)),
        ] {
            assert_eq!(says(config, TARGET), word, "{config}");
        }
    }
}
