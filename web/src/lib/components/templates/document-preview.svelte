<script lang="ts">
	/**
	 * La pagina di un documento in scala nella larghezza disponibile, come uscirà sulla carta scelta.
	 * Isolata: l'HTML del modello non esegue niente.
	 */
	let { html, paper, title }: { html: string; paper: string; title: string } = $props();

	// pagina in pixel CSS a 96 dpi
	const sheet: Record<string, [number, number]> = {
		a4: [794, 1123],
		a6: [397, 559],
		cr80: [324, 204],
		// un'email nella larghezza di un client di posta
		email: [680, 820]
	};
	let width = $state(0);
	const [pageWidth, pageHeight] = $derived(sheet[paper] ?? sheet.a4);
	const scale = $derived(width ? Math.min(1, width / pageWidth) : 0.5);
	const padded = $derived(
		html.replace(
			'<body>',
			`<body style="margin:0;padding:${paper === 'cr80' || paper === 'email' ? '0' : '0.4in'}">`
		)
	);
</script>

<div bind:clientWidth={width} class="overflow-hidden rounded-md border bg-white">
	<div style:height="{pageHeight * scale}px">
		<iframe
			{title}
			sandbox=""
			srcdoc={padded}
			style:width="{pageWidth}px"
			style:height="{pageHeight}px"
			style:transform="scale({scale})"
			class="origin-top-left border-0"
		></iframe>
	</div>
</div>
