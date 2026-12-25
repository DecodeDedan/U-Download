/** The files a page links to, to tick and download. Google Play edition only. */
export default function PageFiles({ files, chosen, onChosen }) {
  const all = chosen.length === files.length;
  const toggle = (url) => onChosen(chosen.includes(url) ? chosen.filter((u) => u !== url) : [...chosen, url]);
  return (
    <section className="preview page-files" aria-label="Files on this page">
      <div className="preview__lines">
        <p className="preview__title">Files on this page</p>
        <p className="preview__meta">
          <span className="num">{files.length}</span> found. Tick what you want, then press Download.
        </p>
      </div>
      <div className="preview__controls">
        <button type="button" className="btn btn-sm btn-quiet" onClick={() => onChosen(all ? [] : files.map((f) => f.url))}>
          {all ? "Select none" : "Select all"}
        </button>
        <span className="preview__meta num">{chosen.length} selected</span>
      </div>
      <ol className="playlist">
        {files.map((file) => (
          <li key={file.url}>
            <label className="playlist__item page-files__item">
              <input type="checkbox" checked={chosen.includes(file.url)} onChange={() => toggle(file.url)} />
              <span className="page-files__name">{file.name}</span>
            </label>
          </li>
        ))}
      </ol>
    </section>
  );
}
