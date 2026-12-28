"""Generate the WiX component list and the RTF shown by Windows Installer."""

import sys
import uuid
from pathlib import Path
from xml.sax.saxutils import quoteattr


def write_components(root: Path) -> None:
    docs = {
        "DOCS": ["README.md", "LICENSE", "LICENSE-MIT", "dist/THIRD-PARTY-NOTICES.txt"],
        "ASSETDIR": [],
        "CREDITS": ["assets/ocs/LICENSE", "assets/ocs/NOTICE.txt"],
        "TESTDOC": sorted(p.relative_to(root).as_posix() for p in (root / "tests").glob("*.md")),
        "REPRO": ["tests/repro/README.md"],
    }
    output = ['<Include xmlns="http://wixtoolset.org/schemas/v4/wxs">']
    for key, files in docs.items():
        # A stable component GUID per directory supports repair and upgrades.
        url = f"https://github.com/ArtemChalov/Open-SPDS/installer/{key}"
        guid = str(uuid.uuid5(uuid.NAMESPACE_URL, url)).upper()
        output.append(f'<Component Id="Docs{key}" Guid="{guid}" Directory="{key}">')
        output.append(
            r'<RegistryValue Root="HKCU" Key="Software\OpenSPDS\Installer" '
            f'Name="{key}" Type="integer" Value="1" KeyPath="yes" />'
        )
        output.append(f'<RemoveFolder Id="{key}" On="uninstall" />')
        for index, name in enumerate(files):
            if not (root / name).is_file():
                raise FileNotFoundError(root / name)
            output.append(f'<File Id="File{key}{index}" Source={quoteattr(name)} />')
        output.append("</Component>")
    output.append("</Include>")
    Path("Documents.wxi").write_text("\n".join(output), encoding="utf-8")


def rtf_text(text: str) -> str:
    result = []
    for char in text:
        if char in "\\{}":
            result.append("\\" + char)
        elif char == "\n":
            result.append(r"\par ")
        elif ord(char) > 127:
            encoded = char.encode("utf-16-le")
            for offset in range(0, len(encoded), 2):
                unit = int.from_bytes(encoded[offset:offset + 2], "little", signed=True)
                result.append(rf"\u{unit}?")
        else:
            result.append(char)
    return "".join(result)


def write_license(root: Path) -> None:
    info = (
        "Расширение для Open CAD Studio 2026.53, API 108.\n"
        "Закройте редактор перед установкой. Пакет обновляет Open SPDS в профиле текущего "
        "пользователя. При переходе с EXE сначала удалите предыдущую установку через настройки "
        "Windows.\n\n"
    )
    license_text = (root / "LICENSE").read_text(encoding="utf-8")
    document = (
        r"{\rtf1\ansi\deff0{\fonttbl{\f0 Segoe UI;}}\f0\fs20 "
        + rtf_text(info) + r"\fs18 " + rtf_text(license_text) + "}"
    )
    Path("License.rtf").write_text(document, encoding="ascii")


if __name__ == "__main__":
    project = Path(sys.argv[1])
    write_components(project)
    write_license(project)
