# ONIX (oni0nfr1's UNIX) kernel

최종 작성 시점: 첫 커밋 이전

취미로 개발하는 최소 규모 커널입니다.
이름에는 UNIX가 들어가나 POSIX 표준과 엄격히 일치하지 않으며, 일부 설계가 개조된 독자 커널을 목표로 합니다.

## 하드웨어 요구사항

아직 명확히 정해지거나 확인되지 않았으나, x86-64 환경을 기준으로 개발할 예정입니다.

## 소스 빌드

### 요구 사항

- cargo와 rustc 툴체인
- Git
- Make
- C 컴파일러 (Limine 설치 도구를 실행하기 위해 필요)
- x86 QEMU (Linux일 시 권장)

### Linux

```bash
cargo mkimg -k <kernel-bin-path>
```

### Windows

현 시점 미지원.

```powershell
placeholder
```
windows에는 QEMU를 사용할 수 없으므로, 빌드된 커널 이미지를 별도 VM으로 부팅해야 합니다.

## 문서

| 문서                       | 한국어                                         | English                                         |
| -------------------------- | ---------------------------------------------- | ----------------------------------------------- |
| 메모리 레이아웃            | [한국어](docs/ko/memory-layout.md)             | [English](docs/en/memory-layout.md)             |
| 커널 스택 사용량 분석 계획 | [한국어](docs/ko/stack-usage-analysis-plan.md) | [English](docs/en/stack-usage-analysis-plan.md) |
| ONFT 구조와 버전 정책      | [한국어](docs/ko/onft-versioning.md)           | [English](docs/en/onft-versioning.md)           |
| ONFT 1.0 폰트 형식         | [한국어](docs/ko/onft-font-v1.md)              | [English](docs/en/onft-font-v1.md)              |
