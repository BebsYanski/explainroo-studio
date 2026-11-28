import { HashRouter, Route, Routes } from "react-router-dom";
import { ThemeProvider } from "./theme";
import { ToastProvider } from "./toast";
import Layout from "./Layout";
import Projects from "./pages/Projects";
import ProjectDetailPage from "./pages/ProjectDetail";
import Settings from "./pages/Settings";
import About from "./pages/About";

export default function App() {
  return (
    <ThemeProvider>
      <ToastProvider>
        <HashRouter>
          <Routes>
            <Route element={<Layout />}>
              <Route index element={<Projects />} />
              <Route path="projects/:id" element={<ProjectDetailPage />} />
              <Route path="settings" element={<Settings />} />
              <Route path="about" element={<About />} />
            </Route>
          </Routes>
        </HashRouter>
      </ToastProvider>
    </ThemeProvider>
  );
}
