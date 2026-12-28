use std::path::{Path, PathBuf};

use badpiggies_editor_core::diagnostics::error::{AppError, AppResult};
use badpiggies_editor_core::io::crypto::{SaveFileType, decrypt_save_file, encrypt_save_file};
use badpiggies_editor_core::worker_protocol::LevelFormat;
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "badpiggies-editor", about = "Bad Piggies Editor")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Clone, ValueEnum)]
enum SaveType {
    Progress,
    Contraption,
    Achievements,
}

impl From<SaveType> for SaveFileType {
    fn from(value: SaveType) -> Self {
        match value {
            SaveType::Progress => Self::Progress,
            SaveType::Contraption => Self::Contraption,
            SaveType::Achievements => Self::Achievements,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    Convert {
        input: PathBuf,
        output: PathBuf,
    },
    Decrypt {
        input: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(short = 't', long = "type")]
        save_type: Option<SaveType>,
    },
    Encrypt {
        input: PathBuf,
        output: PathBuf,
        #[arg(short = 't', long = "type")]
        save_type: Option<SaveType>,
    },
}

fn resolve_type(explicit: Option<SaveType>, path: &Path) -> AppResult<SaveFileType> {
    explicit
        .map(Into::into)
        .or_else(|| {
            path.file_name()
                .and_then(|name| name.to_str())
                .and_then(SaveFileType::detect)
        })
        .ok_or_else(|| {
            AppError::invalid_data(format!("cannot detect save type from {}", path.display()))
        })
}

fn run(command: Command) -> AppResult<()> {
    match command {
        Command::Convert { input, output } => convert(input, output),
        Command::Decrypt {
            input,
            output,
            save_type,
        } => decrypt(input, output, save_type),
        Command::Encrypt {
            input,
            output,
            save_type,
        } => encrypt(input, output, save_type),
    }
}

fn convert(input: PathBuf, output: PathBuf) -> AppResult<()> {
    let format = |path: &Path, description: &str| {
        LevelFormat::from_path(path).ok_or_else(|| {
            let ext = path.extension().unwrap_or_default().to_string_lossy();
            AppError::invalid_data(format!("unsupported {description} extension: {ext}"))
        })
    };
    let level = format(&input, "input")?.parse(std::fs::read(&input)?)?;
    let bytes = format(&output, "output")?.encode(&level)?;
    std::fs::write(&output, bytes)?;
    eprintln!("{} -> {}", input.display(), output.display());
    Ok(())
}

fn decrypt(input: PathBuf, output: Option<PathBuf>, save_type: Option<SaveType>) -> AppResult<()> {
    let file_type = resolve_type(save_type, &input)?;
    let xml = decrypt_save_file(&file_type, &std::fs::read(&input)?)?;
    if let Some(output) = output {
        std::fs::write(output, xml)?;
    } else {
        use std::io::Write;
        std::io::stdout().write_all(&xml)?;
    }
    Ok(())
}

fn encrypt(input: PathBuf, output: PathBuf, save_type: Option<SaveType>) -> AppResult<()> {
    let file_type = resolve_type(save_type, &output)?;
    let bytes = encrypt_save_file(&file_type, &std::fs::read(input)?)?;
    std::fs::write(output, bytes)?;
    Ok(())
}

pub(super) fn requested() -> bool {
    std::env::args_os().nth(1).is_some_and(|arg| {
        matches!(arg.to_str(), Some("-h" | "--help" | "help"))
            || Cli::command().find_subcommand(&arg).is_some()
    })
}

pub(super) fn dispatch() -> Option<u8> {
    let command = Cli::parse().command?;
    Some(match run(command) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Error: {error}");
            1
        }
    })
}
