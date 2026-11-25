import { useEffect, useState } from "react";
import { errorMessage, getDbInfo, type DbInfo } from "../api";

export default function About() {
  const [info, setInfo] = useState<DbInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getDbInfo()
      .then(setInfo)
      .catch((e) => setError(errorMessage(e)));
  }, []);

  return (
    <div>
      <h1 className="text-xl font-semibold">About</h1>
      <p className="mt-2 text-sm text-zinc-600 dark:text-zinc-400">
        Explainroo Studio is a desktop interface for the Explainroo video workflow. Explainroo stays
        responsible for production; Studio provides project management, orchestration and monitoring.
      </p>
      <h2 className="mt-6 text-sm font-medium">Database</h2>
      {error && <p className="mt-2 text-sm text-red-600 dark:text-red-400">{error}</p>}
      {info && (
        <dl className="mt-2 text-sm text-zinc-600 dark:text-zinc-400">
          <dt className="inline font-medium">Path: </dt>
          <dd className="inline break-all">{info.path}</dd>
          <br />
          <dt className="inline font-medium">Schema version: </dt>
          <dd className="inline">{info.schemaVersion}</dd>
        </dl>
      )}
    </div>
  );
}
