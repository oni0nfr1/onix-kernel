mod cli;

use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::Command,
};

use clap::Parser;
use hadris_block::{
    fat::{
        FatDir, FatVolume, FatVolumeWriteExt,
        format::{FatFormatOptions, FatTypeSelection, FatVolumeFormatter},
        io as hadris_io,
        write::FileWriter,
    },
    part::{GptPartitionEntry, Guid, PartitionInfo, PartitionTable, PartitionTableWriteExt},
    storage::PartitionView,
};
use uuid::Uuid;

use crate::cli::Cli;

const SECTOR_SIZE: u64 = 512;
const IMAGE_SIZE: u64 = 260 * 1024 * 1024;
const WORKSPACE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn main() -> anyhow::Result<()> {
    let command = Cli::parse();
    run(command)?;
    Ok(())
}

fn run(command: Cli) -> anyhow::Result<()> {
    limine_setup::ensure_limine(WORKSPACE_ROOT)?;
    let limine_dir: PathBuf = [WORKSPACE_ROOT, "limine-binary"].iter().collect();

    let mut image = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(command.image_output_path())?;
    image.set_len(260 * 1024 * 1024)?;

    let table = build_partition_table()?;
    table.write_to(&mut image)?;

    // 함수 `build_partition_table`은 다음 파티션 구성을 보장한다.
    // - 1번째 파티션은 BIOS 부트 파티션이다.
    // - 2번째 파티션은 EFI 부트 파티션이다.
    let partitions = table.partitions();
    let _bios_part = partitions[0];
    let efi_part = partitions[1];

    let mut fat_fs = format_efi_part(&mut image, &efi_part)?;

    install_limine(&mut fat_fs, &limine_dir)?;
    install_kernel(&mut fat_fs, command.kernel_bin_path())?;

    fat_fs.sync()?;
    drop(fat_fs); // 이 이후부턴 fat_fs를 쓰면 안 됨
    image.sync_all()?;

    let limine_status = Command::new(limine_dir.join("limine"))
        .arg("bios-install")
        .arg(command.image_output_path())
        .arg("1")
        .status()?;

    if !limine_status.success() {
        anyhow::bail!("failed to install limine BIOS boot code");
    }

    Ok(())
}

fn random_guid() -> Guid {
    Guid::from_bytes(Uuid::new_v4().into_bytes())
}

/// 이 함수의 호출자는 반환받는 파티션 테이블이 다음의 구성을 가진다는 것을 기대한다.
///
/// 1번째 파티션: BIOS 부트 파티션
///
/// 2번째 파티션: EFI 부트 파티션
///
/// 해당 규칙을 깨는 파티션 구성이 있는 시점부터는 파티션 테이블 준비 작업을 별도 모듈로 분리해
/// 파티션 테이블 생성 함수가 각각의 파티션의 용도를 알 수 있게 하는 구조체를 생성하도록 한다.
fn build_partition_table() -> anyhow::Result<PartitionTable> {
    let mut table = PartitionTable::new_gpt(IMAGE_SIZE / SECTOR_SIZE, SECTOR_SIZE as u32);
    let PartitionTable::Gpt { gpt, .. } = &mut table else {
        unreachable!()
    };

    const BIOS_BOOT_START: u64 = 2048;
    const BIOS_BOOT_LEN: u64 = 2048;
    gpt.add_partition(GptPartitionEntry::new(
        Guid::BIOS_BOOT,
        random_guid(),
        BIOS_BOOT_START,
        BIOS_BOOT_START + BIOS_BOOT_LEN - 1,
    ))?;

    const EFI_BOOT_START: u64 = 4096;
    const EFI_BOOT_LEN: u64 = 256 * 1024 * 1024 / SECTOR_SIZE;
    gpt.add_partition(GptPartitionEntry::new(
        Guid::EFI_SYSTEM,
        random_guid(),
        EFI_BOOT_START,
        EFI_BOOT_START + EFI_BOOT_LEN - 1,
    ))?;

    Ok(table)
}

fn format_efi_part<'img, S>(
    image: &'img mut S,
    part_info: &PartitionInfo,
) -> anyhow::Result<FatVolume<PartitionView<'img, S>>>
where
    S: Read + Write + Seek,
{
    let efi_part_view = PartitionView::new(
        image,
        part_info.start_lba * SECTOR_SIZE,
        part_info.size_sectors * SECTOR_SIZE,
    )?;

    let options = FatFormatOptions::new(part_info.size_sectors * SECTOR_SIZE)
        .fat_type(FatTypeSelection::Fat32)
        .volume_label("EFI_BOOT");
    Ok(FatVolumeFormatter::format(efi_part_view, options)?)
}

/// EFI 시스템 파티션 파일시스템에 Limine 부트로더를 설치한다.
///
/// 이 함수가 작성하는 limine.conf 파일은 커널의 바이너리가 EFI 시스템 파티션의 /kernel.elf에 있음을 가정한다.
fn install_limine<S>(
    fat_fs: &mut FatVolume<PartitionView<'_, S>>,
    limine_dir: &Path,
) -> anyhow::Result<()>
where
    S: Read + Write + Seek,
{
    const LIMINE_CONFIG: &str =
        "timeout: 3\n\n/KERNEL\nprotocol: limine\npath: boot():/kernel.elf\n";
    let mut limine_bios = File::open(limine_dir.join("limine-bios.sys"))?;
    let mut bootx64_efi = File::open(limine_dir.join("BOOTX64.EFI"))?;

    let root_dir = fat_fs.root_dir();
    let efi_dir = fat_fs.create_dir(&root_dir, "EFI")?;
    let efi_boot_dir = fat_fs.create_dir(&efi_dir, "BOOT")?;

    fat_fs.open_file(&root_dir, "limine.conf", |writer| {
        writer.write(LIMINE_CONFIG.as_bytes())?;
        Ok(())
    })?;

    fat_fs.open_file(&root_dir, "limine-bios.sys", |writer| {
        copy(&mut limine_bios, writer)?;
        Ok(())
    })?;

    fat_fs.open_file(&efi_boot_dir, "BOOTX64.EFI", |writer| {
        copy(&mut bootx64_efi, writer)?;
        Ok(())
    })?;

    Ok(())
}

fn install_kernel<S>(
    fat_fs: &mut FatVolume<PartitionView<'_, S>>,
    kernel_path: &Path,
) -> anyhow::Result<()>
where
    S: Read + Write + Seek,
{
    let mut kernel_image = File::open(kernel_path)?;

    let root_dir = fat_fs.root_dir();

    fat_fs.open_file(&root_dir, "kernel.elf", |mut writer| {
        copy(&mut kernel_image, &mut writer)?;
        Ok(())
    })?;

    Ok(())
}

trait FatVolumeExt<DATA>
where
    DATA: hadris_io::Read + hadris_io::Write + hadris_io::Seek,
{
    fn open_file<'a>(
        &'a self,
        parent: &FatDir<'a, DATA>,
        name: &str,
        write: impl FnOnce(&mut FileWriter<'a, DATA>) -> anyhow::Result<()>,
    ) -> anyhow::Result<()>;
}

impl<DATA> FatVolumeExt<DATA> for FatVolume<DATA>
where
    DATA: hadris_io::Read + hadris_io::Write + hadris_io::Seek,
{
    fn open_file<'a>(
        &'a self,
        parent: &FatDir<'a, DATA>,
        name: &str,
        write: impl FnOnce(&mut FileWriter<'a, DATA>) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let entry = self.create_file(parent, name)?;
        let mut writer = self.write_file(&entry)?;
        write(&mut writer)?;
        writer.finish()?;
        Ok(())
    }
}

fn copy<'a, R, DATA>(reader: &mut R, writer: &mut FileWriter<'a, DATA>) -> anyhow::Result<u64>
where
    R: ?Sized + Read,
    DATA: hadris_io::Read + hadris_io::Write + hadris_io::Seek,
{
    let mut bytes: u64 = 0;
    let mut buf = [0u8; 8192];
    while let n @ 1.. = reader.read(&mut buf)? {
        let mut written = 0;
        while written < n {
            let m = writer.write(&buf[written..n])?;
            if m == 0 {
                anyhow::bail!("write returned 0 before completion");
            }
            written += m;
        }
        bytes += n as u64;
    }
    Ok(bytes)
}
