# Проверка Open SPDS

Сначала соберите проект через `build.ps1`. Для следующих сценариев нужен Python 3 и исполняемый файл Open CAD Studio с API 100. Запускайте команды из корня проекта в PowerShell. Тесты поднимают отдельный процесс редактора в режиме `--serve` с временным профилем и копией плагина.

```powershell
$env:SPDS_OCS_EXE = 'C:\OpenCADStudio\OpenCADStudio.exe'
foreach ($name in 'native_ribbon','compatibility','axis','axis_styles','level_align','level_move93','level_scale','level_style','level_grip','level_plan') {
    python -X utf8 "tests/$name.py"
    if ($LASTEXITCODE) { throw $name }
}
```

- `native_ribbon` сверяет состав пяти панелей и команды редактора, проверяет построение, перенос, отмену и повтор.
- `compatibility` создаёт четыре вида осей, сохраняет их в DWG и DXF и повторно открывает файлы.
- `axis` проверяет создание серии, выбор, правку, ручки и вывод осей на печать.
- `axis_styles` проверяет обе вкладки общего редактора, сохранение черновиков, отмену, выбор стиля и назначение по умолчанию.
- Сценарии `level_*` проверяют выравнивание, ручки, команду MOVE, стили, масштаб и сохранение отметок на разрезе и плане.

## Контрольные чертежи

Дополнительные проверки используют конкретные файлы с известными дескрипторами объектов и значениями отметок. Рабочие DWG не публикуются. Чтобы использовать собственные файлы, адаптируйте контрольные значения в соответствующем сценарии. В переменных среды укажите полные пути.

| Переменная | Эталон | Сценарии в tests |
| --- | --- | --- |
| `SPDS_AXIS_SAMPLE` | Четыре прямые оси с марками 1, 2, 3 и А | axis |
| `SPDS_AXIS_STYLES` | Пользовательский стиль и пятая ось | axis_styles |
| `SPDS_AXIS_RETURNED` | Изменённый в AutoCAD стиль «Фасад» | Тест Rust |
| `SPDS_PLAN_SIX` | Шесть отметок на плане | level_plan_display |
| `SPDS_NET_SAMPLE` | 7 отметок на разрезе | level_source, level_display, level_render |
| `SPDS_POINT_SAMPLE` | 12 отметок, включая две с совпавшими вершинами | level_source, level_render |
| `SPDS_CURRENT_SAMPLE` | Вариант с одной парой совпавших вершин, необязательный | level_render |
| `SPDS_MIXED_SAMPLE` | 5 полилиний и 5 блоков | level_mixed93 |
| `SPDS_PLAN_SAMPLE` | 3 отметки в рамке | level_plan93 |
| `SPDS_PLAN_VARIANTS` | Рамка, подчёркивание и текст | level_plan93 |

Например, для проверки плана задайте обе переменные для плана и выполните `python -X utf8 tests/level_plan93.py`. Дополнительные тесты Rust с контрольными DWG запускаются через `cargo test --release --locked -- --ignored`. Для них нужны `SPDS_NET_SAMPLE`, `SPDS_PLAN_SAMPLE`, `SPDS_PLAN_VARIANTS` и три переменные `SPDS_AXIS_*` из таблицы.
