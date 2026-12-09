# Datasheets

The vendor documents are **not** in this repository: their copyright holders keep all
rights. Download them from the sources below and check the SHA-256 hashes. Local copies
in this folder are ignored by git (`.gitignore`), so the file names below work as they
are.

| File | Document | Copyright holder | Source | SHA-256 |
|---|---|---|---|---|
| `TOF400F_User-Manual.pdf` | TOF400F laser ranging sensor user manual (English) | the module vendor (not named) | [banggood](http://myosuploads3.banggood.com/products/20210224/20210224033328TOF400F.pdf) | `ab0bcde988874779514abbe6127bd4816e03bc75a1d390a155b6d314074fa725` |

The VL53L1X I²C driver follows ST's Ultra Lite Driver (STSW-IMG009) as published in
[`stm32duino/VL53L1X`](https://github.com/stm32duino/VL53L1X) (BSD 3-Clause). ST's
VL53L1X datasheet is on [st.com](https://www.st.com/en/imaging-and-photonics-solutions/vl53l1x.html).
