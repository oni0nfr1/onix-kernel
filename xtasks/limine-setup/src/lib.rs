use std::{
    fs::File,
    path::Path,
    process::Command,
};

use flate2::read::GzDecoder;
use tar::Archive;

const LIMINE_RELEASE_URL: &str =
    "https://github.com/Limine-Bootloader/Limine/releases/latest/download/limine-binary.tar.gz";

/// GitHub의 Limine 바이너리 배포본을 `path`로 다운로드한다
pub fn download_bin_release(path: &Path) -> anyhow::Result<()> {
    let mut release = reqwest::blocking::get(LIMINE_RELEASE_URL)?.error_for_status()?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::File::create(path)?;
    std::io::copy(&mut release, &mut file)?;
    Ok(())
}

/// `archive` 경로의 .tar.gz 파일을 압축 해제하여 `output_dir` 경로의 디렉토리로 내놓는다.
pub fn unpack_tar_gz(archive: &Path, output_dir: &Path) -> anyhow::Result<()> {
    let tar_gz = File::open(archive)?;
    let decoder = GzDecoder::new(tar_gz);
    let mut archive = Archive::new(decoder);
    archive.unpack(output_dir)?;
    Ok(())
}

/// `dir`을 작업 디렉토리로 하여 make를 실행한다
pub fn run_make(dir: &Path) -> anyhow::Result<()> {
    let exit_status = Command::new("make").current_dir(dir).status()?;
    if !exit_status.success() {
        anyhow::bail!("make failed with status: {exit_status}");
    }
    Ok(())
}

/// limine 배포본 다운로드, 압축 해제, make 실행까지 한 번에 진행한다
pub fn ensure_limine(path: impl AsRef<Path>) -> anyhow::Result<()> {
    let workspace_root_path = path.as_ref().to_path_buf();

    let archive_download_path = workspace_root_path
        .join("target")
        .join("download_cache")
        .join("limine-binary.tar.gz");

    let mut limine_dir = path.as_ref().to_path_buf();
    limine_dir.push("limine-binary");

    if !limine_dir.exists() {
        if !archive_download_path.exists() {
            download_bin_release(&archive_download_path)?;
        }
        unpack_tar_gz(&archive_download_path, &workspace_root_path)?;
    }

    run_make(&limine_dir)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 테스트용 임시 파일이 들어가는 경로.
    ///
    /// 현재는 워크스페이스 루트 기준 target/test/
    ///
    /// .gitignore에 포함되는 경로여야 함.
    const TEST_TMP_DIR: &str = "../../target/test";

    #[test]
    fn download_test() {
        let path: PathBuf = [TEST_TMP_DIR, "limine-binary-download-test.tar.gz"]
            .iter()
            .collect();

        download_bin_release(&path).expect("download failed");
    }

    #[test]
    fn unpack_test() {
        let archive_path: PathBuf = [TEST_TMP_DIR, "limine-binary-unpack-test.tar.gz"]
            .iter()
            .collect();

        let output_dir: PathBuf = [TEST_TMP_DIR].iter().collect();

        if !archive_path.exists() {
            download_bin_release(&archive_path).expect("file not found and download failed");
        }

        unpack_tar_gz(&archive_path, &output_dir).expect("unpack failed");
    }

    #[test]
    fn make_test() {
        let limine_dir: PathBuf = [TEST_TMP_DIR, "limine-binary"].iter().collect();

        let test_dir = PathBuf::from(TEST_TMP_DIR);

        if !limine_dir.exists() {
            println!("limine directory not found, unpacking...");

            let archive_path: PathBuf = [TEST_TMP_DIR, "limine-binary-unpack-test.tar.gz"]
                .iter()
                .collect();

            if !archive_path.exists() {
                println!("limine archive not found, downloading before unpacking...");
                download_bin_release(&archive_path).expect("file not found and download failed");
            }

            unpack_tar_gz(&archive_path, &test_dir).expect("unpack failed");
        }

        run_make(&limine_dir).expect("make failed");
    }
}
