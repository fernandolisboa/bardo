//! A filter graph on its way to ffmpeg. Windows starts no program with more
//! than 32,767 characters of arguments, and a window that follows someone
//! through a long clip (#710) takes more than that to say, so a long graph
//! goes in a file.

use super::MediaError;
use super::captions::TempFile;

/// The longest graph given as an argument, which leaves room for the inputs
/// beside it.
const LONGEST_ARGUMENT: usize = 8_000;

/// One run's graph; its file, if it has one, lives as long as this does.
#[derive(Debug)]
pub(super) enum Graph {
    Short(String),
    Long(TempFile),
}

impl Default for Graph {
    fn default() -> Self {
        Graph::Short(String::new())
    }
}

impl Graph {
    pub(super) fn of(text: String) -> Result<Graph, MediaError> {
        Ok(if text.len() <= LONGEST_ARGUMENT {
            Graph::Short(text)
        } else {
            Graph::Long(TempFile::write("graph.txt", text.as_bytes())?)
        })
    }

    pub(super) fn args(&self) -> [String; 2] {
        match self {
            Graph::Short(text) => ["-filter_complex".into(), text.clone()],
            // ffmpeg reads the value of `-/option` from the file named.
            Graph::Long(file) => [
                "-/filter_complex".into(),
                file.path().to_string_lossy().into_owned(),
            ],
        }
    }
}
