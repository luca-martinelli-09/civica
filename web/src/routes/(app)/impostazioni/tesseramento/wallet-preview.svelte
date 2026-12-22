<script lang="ts">
	import type { Schemas } from '#lib/api.js';
	import { m } from '#lib/paraglide/messages.js';
	import { fieldLabels, sample } from './wallet-fields.js';

	/**
	 * Anteprima della tessera in Google Wallet, coi posti fissi del pass «Generic»: logo e titolo,
	 * sottotitolo e nome, le righe di dati, il QR e in fondo l'immagine grande. I dati sono d'esempio.
	 */
	let {
		design,
		title,
		color,
		logo,
		hero
	}: {
		design: Schemas['Design'];
		title: string;
		color: string;
		logo: string | null;
		hero: string | null;
	} = $props();

	// Google sceglie il testo chiaro o scuro dallo sfondo: qui lo stesso, a occhio
	function dark(hex: string) {
		const c = hex.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i);
		if (!c) return true;
		const [r, g, b] = c.slice(1).map((x) => parseInt(x, 16));
		return 0.299 * r + 0.587 * g + 0.114 * b < 150;
	}
	const light = $derived(dark(color));
	// i moduli del QR finto, fuori dai tre angoli
	const dots = Array.from({ length: 441 }, (_, n) => [n % 21, Math.floor(n / 21)]).filter(
		([x, y]) =>
			(x * y + x + 2 * y) % 3 === 0 && !((x < 8 && y < 8) || (x > 12 && y < 8) || (x < 8 && y > 12))
	);
	const label = (i: Schemas['WalletItem']) => i.label?.trim() || fieldLabels[i.field]();
</script>

<figure class="mx-auto flex w-full max-w-80 flex-col gap-2 self-start lg:sticky lg:top-28">
	<div
		class="overflow-hidden rounded-[1.75rem] shadow-lg ring-1 ring-black/10"
		style:background={color}
		style:color={light ? '#fff' : '#1f1f1f'}
	>
		<div class="flex items-center gap-3 px-5 pt-5">
			{#if design.show_logo}
				<span
					class="flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-full bg-white"
				>
					{#if logo}<img src={logo} alt="" class="size-full object-cover" />{/if}
				</span>
			{/if}
			<span class="truncate text-sm font-medium">{design.card_title?.trim() || title}</span>
		</div>
		<div class="mx-5 mt-4 border-t border-current/20"></div>
		<div class="px-5 pt-4">
			{#if design.subheader?.trim()}
				<p class="text-xs opacity-80">{design.subheader}</p>
			{/if}
			<p class="text-2xl leading-tight">{sample.name}</p>
		</div>
		{#each design.rows as row, r (r)}
			<div
				class="grid gap-3 px-5 pt-4"
				style:grid-template-columns="repeat({row.length}, minmax(0, 1fr))"
			>
				{#each row as item, i (i)}
					<div
						class="min-w-0"
						class:text-center={row.length === 3 && i === 1}
						class:text-right={row.length > 1 && i === row.length - 1}
					>
						<p class="truncate text-xs opacity-80">{label(item)}</p>
						<p class="truncate text-base">{sample[item.field]}</p>
					</div>
				{/each}
			</div>
		{/each}
		<div class="flex flex-col items-center gap-1 px-5 pt-6 pb-5">
			<div class="rounded-xl bg-white p-3">
				<svg viewBox="0 0 21 21" class="size-28" aria-hidden="true">
					<!-- QR finto: tre angoli e un motivo fisso -->
					{#each [[0, 0], [14, 0], [0, 14]] as [x, y] (`${x}-${y}`)}
						<rect {x} {y} width="7" height="7" fill="#000" />
						<rect x={x + 1} y={y + 1} width="5" height="5" fill="#fff" />
						<rect x={x + 2} y={y + 2} width="3" height="3" fill="#000" />
					{/each}
					{#each dots as [x, y] (`${x}-${y}`)}
						<rect {x} {y} width="1" height="1" fill="#000" />
					{/each}
				</svg>
			</div>
			{#if design.barcode_text}
				<p class="text-xs" style:color={light ? '#fff' : '#1f1f1f'}>
					{sample[design.barcode_text]}
				</p>
			{/if}
		</div>
		{#if hero}
			<img src={hero} alt="" class="aspect-[1032/812] w-full object-cover" />
		{/if}
	</div>
	<figcaption class="text-center text-xs text-muted-foreground">
		{m.wallet_preview_hint()}
	</figcaption>
</figure>
