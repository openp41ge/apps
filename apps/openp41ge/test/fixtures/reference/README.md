# Reference PDFs

The fixtures in `../docx`, `../xlsx` and `../pptx` as Office and LibreOffice turn them into PDFs. The
converter's are measured against Office's (`convert/tools/check.mjs` checks every line), and all of them
check the reader (`test/reader.test.mjs`: their text, against pdf.js's in `pdfjs-text.json`):

- `word/`: Microsoft Word 16.115 for Mac, File › Save As…, File Format PDF ("Best for electronic
  distribution and accessibility"), with Office's own fonts.
- `excel/`: Microsoft Excel 16.115 for Mac, `save workbook as … file format PDF file format`
  (AppleScript), every sheet, on a Mac set to British English (the built-in currency formats show
  £). Excel for Mac prints on a grid of 72 to the inch, so its PDFs differ from Windows Excel's;
  the converter follows the Mac's (see `convert/src/xlsx.rs`).
- `powerpoint/`: Microsoft PowerPoint 16.115 for Mac, `save … as save as PDF` (AppleScript), after
  the user had exported once by hand (File › Export…) so PowerPoint could write to the folder.
- `libreoffice/`: LibreOffice 26.8.3.1, `soffice --headless --convert-to pdf`.

The bar the converter is held to: for each document, ours at least as close to Office's as
LibreOffice's is. (The tool that measured that, pages, lines and ink, is SmartDoc's, in
tw050x/smartdesktop: `apps/smartdoc/packages/pdf/tools/compare.mjs`.) Make the references, and
`pdfjs-text.json`, again whenever a fixture changes.
