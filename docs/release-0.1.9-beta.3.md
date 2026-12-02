# Tequesta 0.1.9-beta.3 — A/B test

This pre-release adds an **opt-in** launcher setting for the startup compute-pipeline prewarm. It is an experiment, not a confirmed fix. It does not make pipeline compilation synchronous or change the compute wait budget.

## Install and configure

1. Install `Tequesta-Setup-0.1.9-beta.3.exe` over the existing installation, or use `Tequesta-0.1.9-beta.3-portable.zip`.
2. In the launcher, open **Settings → Graphics** and locate **Startup Compute Prewarm (A/B)**. The default is **OFF**.
3. Fully close and restart the game between test runs so each run starts with the selected setting.

## RTX 3050 — black screen / `0x80000003`

Please compare the same scene and settings twice:

1. Run with **Startup Compute Prewarm (A/B) = OFF**. Record whether the black screen/assertion occurs and how long startup takes.
2. Set it to **ON**, fully restart the game, and repeat the same scene. Record whether the outcome changes.

For both runs, please send the complete crash report ZIP (including `report.md`, `runtime.log` and `victory-settings.txt`, if present) and note the GPU, driver version, setting value, whether the title reached gameplay, and approximate time to failure. Please do not change other graphics options between runs. If the launcher shows the option ON but the log does not mention the A/B prewarm, include that detail too.

## RTX 4060 Ti — access violation / `0xc0000005`

This is a separate investigation. The available report showed `0x8007000E` allocation failures before the access violation; the startup-compute option is not expected to address that memory-allocation path. If testing beta.3, please leave the option OFF unless separately asked, and send the full report ZIP plus the runtime log around the allocation errors. Include peak system memory/VRAM usage if available.

## Send feedback

Use the launcher's **Open a GitHub issue** action or reply in the existing report thread with the complete report ZIP. Please state whether the run used the A/B option and avoid posting only a screenshot; logs are needed to distinguish a changed startup path from an unrelated crash.
