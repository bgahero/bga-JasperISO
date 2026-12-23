use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Progress {
    pub bytes_written: u64,
    pub bytes_total: u64,
    pub files_completed: u64,
    pub files_total: u64,
    pub current_file: String,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        if self.bytes_total == 0 {
            if self.files_total == 0 {
                0.0
            } else {
                (self.files_completed as f32 / self.files_total as f32).clamp(0.0, 1.0)
            }
        } else {
            (self.bytes_written as f32 / self.bytes_total as f32).clamp(0.0, 1.0)
        }
    }
}
