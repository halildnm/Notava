pub mod genius;
pub mod models;
pub mod parser;
pub mod repository;

pub use genius::{align_annotations_to_lines, fetch_genius_annotations, GeniusAnnotation};
pub use models::{LyricLine, LyricWord, LyricsResult};
pub use repository::LyricsRepository;
