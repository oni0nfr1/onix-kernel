use std::path::{Path, PathBuf};

use clap::Parser;

#[derive(Parser)]
pub struct Cli {
    /// path to kernel image file
    #[arg(short, long)]
    kernel: PathBuf,

    /// image output path
    #[arg(short, long, default_value = "./kernel.hdd")]
    output: PathBuf,
}

impl Cli {
    pub fn kernel_bin_path(&self) -> &Path {
        &self.kernel
    }

    pub fn image_output_path(&self) -> &Path {
        &self.output
    }
}
