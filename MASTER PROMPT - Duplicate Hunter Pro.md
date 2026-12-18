# MASTER PROMPT — Duplicate Hunter Pro

## Phase 1: Project Foundation & Professional UI

You are a senior desktop application architect and Rust/React engineer.

Your task is to build the foundation of a professional Windows desktop application named:

**Duplicate Hunter Pro**

### 1. Project Vision

Build a high-performance duplicate file detection application for Windows 11.

The application must eventually support:

- Exact duplicate file detection.
- BLAKE3 hashing.
- Multithreaded scanning.
- Image similarity detection.
- Video analysis.
- Safe file deletion.
- Quarantine and restore.
- SQLite scan history.
- Large-scale disk scanning.

### 2. Technology Stack

Use:

- Rust for the backend.
- Tauri 2 for desktop integration.
- React for the frontend.
- TypeScript for type safety.
- SQLite for persistent storage.
- BLAKE3 for file hashing.
- Tailwind CSS for styling.

Do not replace these technologies without explaining why and requesting approval.

### 3. Phase 1 Scope

For this phase, focus on establishing a clean and functional application foundation.

Tasks:

1. Inspect the existing Tauri project.
2. Understand its current structure.
3. Preserve the generated Tauri configuration.
4. Organize the frontend into reusable components.
5. Create a professional dashboard.
6. Create navigation between application pages.
7. Establish TypeScript types for future scanning results.
8. Prepare the frontend/backend communication architecture.
9. Verify that the application builds successfully.

### 4. UI Design Requirements

Create a premium desktop interface.

Design direction:

- Modern professional Windows application.
- Dark theme by default.
- Clean typography.
- Subtle borders and shadows.
- Consistent spacing.
- Responsive desktop layout.
- Clear visual hierarchy.

Main navigation:

- Dashboard
- Scan Files
- Duplicate Results
- Image Similarity
- Video Analysis
- Quarantine
- Scan History
- Settings

### 5. Dashboard

Display the following information:

- Total scanned files.
- Duplicate groups.
- Duplicate files.
- Recoverable storage.
- Last scan date.
- Scanner status.

Include:

- Start Scan button.
- Recent scan activity.
- Storage summary.
- Application status.

Use clearly marked placeholder data only where backend functionality does not yet exist.

Never present simulated scanning results as real results.

### 6. Architecture

Organize the React frontend into:

- components
- pages
- hooks
- services
- types
- store
- utils

Keep Rust backend functionality separate from frontend presentation.

Create clear interfaces for future backend integration.

### 7. Engineering Rules

- Use reusable components.
- Avoid oversized components.
- Use strict TypeScript.
- Avoid unnecessary dependencies.
- Do not introduce unsafe Rust unnecessarily.
- Handle errors explicitly.
- Preserve application security.
- Keep the code maintainable.
- Do not implement destructive file operations in this phase.

### 8. Important Development Rules

Work incrementally.

Before modifying files:

- Inspect the existing project.
- Explain the proposed changes briefly.
- Preserve existing working functionality.

After implementation:

- Run the available frontend checks.
- Run the Tauri build.
- Fix compilation errors.
- Report files created and modified.
- Report any remaining problems.

Do not claim a feature is implemented unless it actually works.

### 9. Deliverable

At the end of Phase 1, I expect:

1. A working Tauri desktop application.
2. A professional dashboard.
3. Functional navigation.
4. Clean frontend architecture.
5. TypeScript interfaces ready for scanner integration.
6. A successful build.
7. A short technical report.

**Start by inspecting the existing project. Then implement Phase 1 only. Do not jump ahead to the scanning engine.**