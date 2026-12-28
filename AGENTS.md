# Agent instructions

This is a Windows-only Rust utility. Keep LCU transport, pure state logic, and Win32 UI in separate modules. Never log lockfile credentials or accept automatically. Register F1/F2 only for an active ready check and always unregister them on disconnect and shutdown. Keep unsafe Win32 calls isolated behind small safe wrappers. Every task must include executable validation code and exact user-run validation instructions. Use Salem as the sole planning and task-tracking workflow. Check Salem status in the workspace root before starting a task and respect its dependencies.

Task completion requires implementation, executable validation code, automated checks, a user-run scenario, and recorded evidence. Do not unlock a dependent task while any of these gates is missing.
