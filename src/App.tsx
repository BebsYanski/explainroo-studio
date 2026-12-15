import { HashRouter, Route, Routes } from "react-router-dom";
import { ThemeProvider } from "./lib/theme";
import { ToastProvider } from "./components/ui";
import AppShell from "./components/layout/AppShell";
import DashboardPage from "./features/dashboard/DashboardPage";
import ProjectsPage from "./features/projects/ProjectsPage";
import ProjectDetailPage from "./features/projects/ProjectDetailPage";
import SettingsPage from "./features/settings/SettingsPage";
import FilesPage from "./features/files/FilesPage";
import AssetsPage from "./features/assets/AssetsPage";
import DiagnosticsPage from "./features/diagnostics/DiagnosticsPage";
import AboutPage from "./features/settings/AboutPage";
import ProvidersPage from "./features/settings/ProvidersPage";

export default function App() {
  return (
    <ThemeProvider>
      <ToastProvider>
        <HashRouter>
          <Routes>
            <Route element={<AppShell />}>
              <Route index element={<DashboardPage />} />
              <Route path="projects" element={<ProjectsPage />} />
              <Route path="projects/:id" element={<ProjectDetailPage />} />
              <Route path="projects/:id/files" element={<FilesPage />} />
              <Route path="projects/:id/assets" element={<AssetsPage />} />
              <Route path="diagnostics" element={<DiagnosticsPage />} />
              <Route path="settings" element={<SettingsPage />} />
              <Route path="settings/providers" element={<ProvidersPage />} />
              <Route path="about" element={<AboutPage />} />
            </Route>
          </Routes>
        </HashRouter>
      </ToastProvider>
    </ThemeProvider>
  );
}
