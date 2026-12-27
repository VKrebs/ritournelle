//! The size budget of the file that browsers download.

use std::io::{self, Write};

use flate2::Compression;
use flate2::write::GzEncoder;

/// The most bytes that browsers may have to download, after gzip.
pub const BUDGET: u64 = 150_000;

/// The number of bytes left after gzip at its highest level.
pub fn compressed_size(content: &[u8]) -> io::Result<u64> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(content)?;
    Ok(encoder.finish()?.len() as u64)
}

/// Refuses a size over the budget, with both numbers in the message.
pub fn check(size: u64, budget: u64) -> Result<(), String> {
    if size <= budget {
        return Ok(());
    }
    Err(format!(
        "the compressed file is {size} bytes, over the budget of {budget} bytes."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_the_size_after_compression() {
        let content = b"the same words again and again. ".repeat(1_000);
        let size = compressed_size(&content).unwrap();
        assert!(size > 0 && size < content.len() as u64, "{size}");
    }

    #[test]
    fn refuses_a_file_over_budget_and_tells_both_numbers() {
        assert_eq!(check(150_000, 150_000), Ok(()));
        let message = check(150_001, 150_000).unwrap_err();
        assert!(message.contains("150001") && message.contains("150000"));
    }
}
