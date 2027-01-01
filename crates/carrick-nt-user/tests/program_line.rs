//! Which file a line means, against all that `other_files.exe` has heard from Windows about that. Its folders and files are only names here.
use carrick_nt_abi::Win32Error;
use carrick_nt_user::{LiesThere, Look, LooksIn, ProgramLine, WholePath, is_same_name};

const RECORDED: &str = include_str!("../../../tests/oracle/receipts/other_files.json");
/// What Windows said, from the line that begins like this up to the next one that does.
fn part(from: &str, to: &str) -> Vec<String> {
    let (_, its) = RECORDED
        .split_once("\"stdout_raw\": \"")
        .expect("it says something");
    let (its, _) = its.split_once("\",\n").expect("it ends");
    let lines = its.split("\\r\\n").map(|line| {
        let line = line.replace("\\\"", "\"").replace("\\t", "\t");
        line.replace("\\\\", "\\")
    });
    let its = lines.skip_while(|line| !line.starts_with(from));
    let its: Vec<_> = its.take_while(|line| !line.starts_with(to)).collect();
    assert!(!its.is_empty(), "nobody says `{from}`");
    its
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// A folder as the program makes it, with its folders in it.
const HERE: &str = r"C:\here";
const FOLDERS: [&str; 5] = ["caller", "child", "current", "given", "path"];
/// Who is in it, by the whole path, and the number with which it ends. A folder has none.
#[derive(Default)]
struct Files(Vec<(String, Option<u32>)>);
impl Files {
    fn new() -> Files {
        let folders = FOLDERS.map(|its| (format!(r"{HERE}\{its}"), None));
        Files(folders.into())
    }
    /// The number of the file that starts.
    fn starts(&self, line: &str, current: &str) -> Result<u32, Win32Error> {
        // The path as the kernel would get it, without the drive.
        let below = wide(current.strip_prefix(r"C:\").expect("it's on the drive"));
        let (line, path) = (wide(line), wide(&format!(r"{HERE}\path")));
        let finds = |look: Look<'_>| {
            let folder = match look.folder {
                LooksIn::AsSaid => vec![],
                LooksIn::Callers => wide(&format!(r"{HERE}\caller\")),
                LooksIn::Current => wide(&format!(r"{current}\")),
                LooksIn::System => wide(r"C:\Windows\System32\"),
                LooksIn::Windows => wide(r"C:\Windows\"),
                LooksIn::Listed(its) => [its, &wide(r"\")].concat(),
            };
            let said: Vec<_> = folder.into_iter().chain(look.name()).collect();
            let whole = WholePath::of(&said, &below).expect("somebody says a name");
            let is = |path: &str| {
                let path = wide(path);
                is_same_name(whole.units_backwards(), path.into_iter().rev())
            };
            self.0.iter().find(|(path, _)| is(path)).map(|its| its.1)
        };
        let mut looks = |look: Look<'_>| {
            Ok(match finds(look) {
                None => LiesThere::Nothing,
                Some(None) => LiesThere::Folder,
                Some(Some(_)) => LiesThere::File,
            })
        };
        let found = ProgramLine::of(&line)?.finds(&path, &mut looks)?;
        Ok(finds(found).flatten().expect("it was there"))
    }
}
fn said(its: Result<u32, Win32Error>) -> String {
    match its {
        Ok(number) => format!("it ends with {number:#x}"),
        Err(error) => format!("error {}", error.as_u32()),
    }
}

#[test]
fn a_line_means_the_file_that_it_means_on_windows() {
    let mut files = Files::new();
    let mut seen = 0;
    for theirs in part("only a line, and no name", "a name and another line")
        .iter()
        .skip(1)
    {
        // "there is `one.exe`, which ends with 0x11", or "there are" two of them.
        if let Some(those) = theirs.strip_prefix("  there ") {
            let mut words = those.split('`').skip(1);
            files = Files::new();
            while let (Some(name), Some(ends)) = (words.next(), words.next()) {
                let (_, number) = ends.split_once("0x").expect("a number");
                let number = number.split(|its: char| !its.is_ascii_hexdigit()).next();
                let number = u32::from_str_radix(number.unwrap_or(""), 16).expect("a number");
                files.0.push((format!(r"{HERE}\{name}"), Some(number)))
            }
            continue;
        }
        let (line, _) = theirs
            .strip_prefix("    [")
            .and_then(|its| its.rsplit_once("]: "))
            .expect("a line in brackets");
        let ours = format!("    [{line}]: {}", said(files.starts(line, HERE)));
        let theirs = theirs.trim_end_matches(", the line is as it was true");
        assert_eq!(ours, theirs, "Windows says `{theirs}`");
        seen += 1
    }
    assert_eq!(seen, 50, "lines that Windows was asked about")
}

/// The same program in five folders, and the one that was found goes each time.
#[test]
fn each_folder_has_its_turn() {
    const PLACES: [(&str, &str); 5] = [
        ("the new program's own folder", "child"),
        ("the folder of the one that starts it", "caller"),
        ("the folder in which that one is", "current"),
        ("the folder that it gives to the new program", "given"),
        ("the PATH", "path"),
    ];
    const NAME: &str = "found.exe";
    let one_by_one = |line: &str, mut there: Vec<usize>, to: &mut Vec<String>| {
        loop {
            let mut files = Files::new();
            for &place in &there {
                let path = format!(r"{HERE}\{}\{NAME}", PLACES[place].1);
                files.0.push((path, Some(place as u32)))
            }
            match files.starts(line, &format!(r"{HERE}\current")) {
                Ok(number) => {
                    let place = number as usize;
                    to.push(format!("    the one in {}", PLACES[place].0));
                    there.retain(|its| *its != place)
                }
                Err(error) => {
                    to.push(format!("    error {}", error.as_u32()));
                    return;
                }
            }
        }
    };
    for (head, next, line) in [
        (
            "a line that says `found.exe`",
            "a line that says `found`",
            "found.exe x",
        ),
        (
            "a line that says `found`",
            r"a line that says `.\",
            "found x",
        ),
        (
            r"a line that says `.\found.exe`",
            "a name `found.exe`",
            r".\found.exe x",
        ),
    ] {
        let theirs = part(head, next);
        let mut ours = vec![theirs[0].clone()];
        for (nth, (place, _)) in PLACES.iter().enumerate() {
            ours.push(format!("  only in {place}"));
            one_by_one(line, vec![nth], &mut ours)
        }
        ours.push("  in all five, and then without the one that was found".to_owned());
        one_by_one(line, (0..PLACES.len()).collect(), &mut ours);
        assert_eq!(ours, theirs, "{head}")
    }
}

/// `found.exe` lies in the `PATH`, and something else is where the caller is.
#[test]
fn a_folder_ends_the_search_and_a_text_is_a_file() {
    let theirs = part("`found.exe` is there in the PATH", "where a program lies");
    let in_path = (format!(r"{HERE}\path\found.exe"), Some(0x11));
    let here = format!(r"{HERE}\current\found.exe");
    // Whether a file is a program is another question. So Windows says nothing of its own here, and the error is that of before.
    const A_TEXT: u32 = 777;
    for (what, is) in [
        ("nothing", None),
        ("a folder of that name", Some(None)),
        ("a text of that name", Some(Some(A_TEXT))),
    ] {
        let mut files = Files::new();
        files.0.push(in_path.clone());
        files.0.extend(is.map(|is| (here.clone(), is)));
        let its = match files.starts("found.exe x", &format!(r"{HERE}\current")) {
            Ok(A_TEXT) => "error 777".to_owned(),
            its => said(its),
        };
        let ours = format!("  {what}: {its}");
        assert!(
            theirs.contains(&ours),
            "ours is `{ours}`, and Windows' are {theirs:?}"
        )
    }
}

/// What nobody has asked Windows, and what is so here: Windows' two folders come before the `PATH`, an empty place in that is none, and an error of whoever looks is the answer.
#[test]
fn the_places_come_in_the_order_of_microsofts_page() {
    let (line, path) = (wide("one  two"), wide(r";D:\a;;b;"));
    let (a, b) = (wide(r"D:\a"), wide("b"));
    let mut all = Vec::new();
    let its = ProgramLine::of(&line).expect("it names somebody");
    let found = its.finds(&path, |look| {
        all.push((
            look.folder,
            String::from_utf16_lossy(&look.name().collect::<Vec<_>>()),
        ));
        Ok(LiesThere::Nothing)
    });
    assert_eq!(found.map(drop), Err(Win32Error::FILE_NOT_FOUND));
    let folders = [
        LooksIn::Callers,
        LooksIn::Current,
        LooksIn::System,
        LooksIn::Windows,
        LooksIn::Listed(&a),
        LooksIn::Listed(&b),
    ];
    let of = |name: &str| folders.map(|folder| (folder, name.to_owned()));
    assert_eq!(all, [of("one.exe"), of("one  two.exe")].concat());
    let fails = its.finds(&path, |_| Err(Win32Error::NOT_ENOUGH_MEMORY));
    assert_eq!(fails.map(drop), Err(Win32Error::NOT_ENOUGH_MEMORY))
}
