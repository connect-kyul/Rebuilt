# 실기기 속도 테스트 안내 (테스트 빌드용)

테스트 PC: RTX 5060 · Ryzen 7 5700X · 16GB · MSI B450M MORTAR MAX
USB 만드는 컴퓨터: M2 MacBook Air

이 브랜치(`claude/youthful-gauss-xmyza6`)에 들어간 변경은 다음과 같습니다.

| 커밋 | 내용 | 체감 예상 |
|---|---|---|
| 53ad0d6 | GPU 펌프가 예산을 넘거나 다른 드라이버가 기다리면 중간에 양보 | 화면·입력 끊김 감소 |
| 83d9e23 | `MUL`/`MADD` 번역 시 레지스터 이동 제거 | 해시·계산 루프 소폭 향상 |
| 16c1e79 | 짧은 반복 루프의 반복 카운터를 메모리 대신 레지스터에 둠 | `strlen`·`memset` 같은 짧은 루프 반복당 약 1사이클 절약 |

## 1. 테스트 빌드 받기

1. GitHub의 `connect-kyul/Rebuilt` 저장소에서 **Actions** 탭을 엽니다.
2. **Test build** 실행 목록에서 이 브랜치의 가장 최근 실행을 고릅니다. 초록색 체크가 떠 있어야 합니다.
3. 페이지 아래쪽 **Artifacts**에서 `stambha-v…-test-<커밋>-macos-universal`을 받습니다.
4. 맥 터미널에서 압축을 풉니다. 파일 이름은 실제 받은 이름으로 바꿔 쓰세요.

```bash
cd ~/Downloads && unzip stambha-*-macos-universal.zip && tar -xzf stambha-*-macos-universal.tar.gz
```

```bash
cd stambha-*-macos-universal && xattr -dr com.apple.quarantine . && ./stambha --version
```

## 2. USB 만들기

USB를 맥에 꽂고 아래 명령을 실행한 뒤, 화면 안내에 따라 USB를 고릅니다.
이미 Stambha USB가 있다면 `create` 대신 `update`를 쓰면 설치된 macOS를 그대로 둡니다.

```bash
sudo ./stambha create
```

## 3. 기준 측정 (옵션 없이)

1. 프로파일링을 켭니다. 엔진 단계별 시간이 로그에 남습니다.

```bash
sudo ./stambha settings --profile on
```

2. PC에서 USB로 부팅합니다.
3. 다음을 재서 적어 둡니다.
   - 전원을 켠 뒤 Apple 로고가 나올 때까지
   - 로그인 화면이 나올 때까지
   - 데스크톱이 나올 때까지
   - 매번 똑같이 할 동작: Finder 열기, 사파리 실행, 설정 앱 열기 등
4. 종료한 뒤 USB를 맥에 꽂고 로그를 저장합니다.

```bash
sudo ./stambha log --output base.txt
```

## 4. 옵션 A/B 비교

USB의 EFI 파티션에 있는 `EFI/stela/stela.cfg`는 한 줄짜리 텍스트 파일입니다.
그 줄 **끝에** 옵션을 하나씩 붙여 가며, 3번과 같은 측정을 반복합니다.
옵션은 한 번에 하나만 바꿔야 어떤 옵션이 효과를 냈는지 알 수 있습니다.

| 순서 | 붙일 옵션 | 무엇을 하는지 | 로그 파일 이름 |
|---|---|---|---|
| A | `--tier2 on` | 자주 실행되는 코드를 더 크게 묶어 다시 번역 | `tier2.txt` |
| B | `--tlbi-keep on` | 페이지 테이블 무효화 때 번역 캐시를 덜 버림 | `tlbi.txt` |
| C | `--share-aliases on` | 같은 코드를 여러 주소에서 함께 씀 | `alias.txt` |
| D | `--pack-preload on` | 쉬는 시간에 USB의 번역 팩을 미리 읽음 | `preload.txt` |

`stela.cfg`는 USB의 **EFI 파티션**에 있습니다. 맥에 USB를 꽂으면 보이는 `STAMBHA` 볼륨은 데이터 파티션이라 거기에는 없습니다.
macOS는 EFI 파티션을 자동으로 마운트하지 않으므로, 먼저 `diskutil list external`에서 TYPE이 `EFI`인 파티션의 이름(예: `disk4s1`)을 확인하고 마운트합니다.

```bash
sudo diskutil mount disk4s1
```

```bash
sudo nano /Volumes/EFI/EFI/stela/stela.cfg
```

`/Volumes/EFI`가 아니면 위 마운트 명령의 출력에 나온 경로를 쓰세요.

**주의: `choices.cfg`가 있으면 `stela.cfg`는 무시됩니다.** 설치를 마친 USB에는 시작 메뉴용 `EFI/stela/choices.cfg`가 생기고, 부팅 메뉴에서 고른 항목(예: macOS)의 줄이 `stela.cfg` 대신 쓰입니다. 로그에 `CHOICE options: its line in \EFI\stela\choices.cfg runs in place of stela.cfg's`가 보이면 이 경우입니다. 그때는 `choices.cfg`를 열어 macOS 항목 줄(이름, 탭, 옵션) **끝에** 옵션을 붙이세요.

```bash
sudo nano /Volumes/EFI/EFI/stela/choices.cfg
```

옵션이 실제로 켜졌는지는 로그로 확인합니다. `--tlbi-keep on`이면 `TLBI KEEP on`이라는 줄이 찍힙니다.
같은 파티션의 `EFI/BOOT/BOOTX64.EFI`가 USB의 부트 프로그램입니다. 이 파일의 크기와 지문(`shasum -a 256`)을 빌드 결과물 `stela.efi`와 비교하면, USB에 든 것이 테스트 빌드인지 확인할 수 있습니다.

> 부팅이 안 되거나 멈추면, 방금 붙인 옵션을 지우면 원래대로 돌아옵니다.
> 이 옵션들은 원작자가 "실기기에서 검증될 때까지 기본은 끔"으로 둔 것입니다.

## 5. 결과 보내기

아래를 대화창에 올려 주세요.

- 3·4번에서 잰 시간 표
- 로그 파일들: `base.txt`, `tier2.txt` 등
- 끊김이 체감되는 상황과, 옵션별로 그 상황이 나아졌는지 나빠졌는지

로그의 `--profile` 출력에는 번역·실행·GPU·디스크 중 어디서 시간을 쓰는지 나옵니다.
이것을 보면 다음 최적화 대상을 추측이 아니라 측정으로 고를 수 있습니다.
