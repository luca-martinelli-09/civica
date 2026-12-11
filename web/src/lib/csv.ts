/** Scarica righe come CSV per Excel (separatore `;`, BOM per gli accenti). */
export function downloadCsv(name: string, rows: (string | number)[][]) {
	const cell = (v: string | number) => {
		const s = String(v);
		return /[";\n]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s;
	};
	const text = rows.map((r) => r.map(cell).join(';')).join('\r\n');
	const url = URL.createObjectURL(new Blob(['﻿', text], { type: 'text/csv;charset=utf-8' }));
	const a = Object.assign(document.createElement('a'), { href: url, download: name });
	a.click();
	URL.revokeObjectURL(url);
}

/** Euro con la virgola, come li legge Excel in italiano. */
export const euros = (cents: number) => (cents / 100).toFixed(2).replace('.', ',');
