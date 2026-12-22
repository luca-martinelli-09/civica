<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import QrCodeIcon from '@lucide/svelte/icons/qr-code';
	import WalletIcon from '@lucide/svelte/icons/wallet';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * La tessera di un socio come la disegna il modello dell'ente (Impostazioni → Modelli → Tessera),
	 * con la validità, il QR grande da mostrare allo sportello e il PDF da stampare.
	 */
	let {
		card,
		person
	}: {
		card: Schemas['PortalCard'];
		person: { id: string; first_name: string; last_name: string };
	} = $props();

	let open = $state(false);
	let width = $state(0);
	const name = $derived(`${person.first_name} ${person.last_name}`);
	const number = $derived(m.card_number({ number: card.member_number }));
	let saving = $state(false);
	let walletError = $state<string | null>(null);

	// il link firmato vale poco: si chiede al momento e si apre subito
	async function saveToWallet() {
		saving = true;
		walletError = null;
		try {
			const { url } = await api<Schemas['WalletLink']>(
				`/portal/people/${person.id}/cards/${card.code}/google-wallet`
			);
			window.location.assign(url);
		} catch (e) {
			walletError = e instanceof ApiError ? e.message : m.error_internal();
			saving = false;
		}
	}
</script>

{#snippet validity()}
	<Chip tone={card.valid ? 'success' : 'danger'}>
		{card.valid ? m.card_valid() : m.card_not_valid()}
	</Chip>
{/snippet}
{#snippet qr(size: string)}
	<!-- eslint-disable-next-line svelte/no-at-html-tags -- SVG del QR generato dal server, senza testo dell'utente -->
	<div class="{size} shrink-0 rounded-lg bg-white p-2 [&>svg]:size-full">{@html card.qr_svg}</div>
{/snippet}

<article class="flex w-full max-w-sm flex-col gap-3" aria-label="{name}, {number}">
	{#if card.page}
		<button
			type="button"
			bind:clientWidth={width}
			onclick={() => (open = true)}
			aria-label={m.card_show_qr_of({ name })}
			class="relative w-full overflow-hidden rounded-xl bg-white shadow-md ring-1 ring-foreground/15 outline-none focus-visible:ring-[3px] focus-visible:ring-ring"
			style:aspect-ratio="{card.page.width} / {card.page.height}"
		>
			<!-- il modello lo scrive l'ente: pagina isolata, senza script né accesso al portale -->
			<iframe
				title={number}
				srcdoc={card.page.html}
				sandbox=""
				tabindex="-1"
				aria-hidden="true"
				scrolling="no"
				class="pointer-events-none absolute top-0 left-0 origin-top-left border-0"
				style:width="{card.page.width}px"
				style:height="{card.page.height}px"
				style:transform="scale({width / card.page.width})"
			></iframe>
		</button>
	{:else}
		<div class="flex items-center gap-4 rounded-xl bg-card p-4 shadow-md ring-1 ring-foreground/15">
			<div class="flex min-w-0 flex-1 flex-col">
				<span class="text-sm text-muted-foreground">{card.entity_name}</span>
				<span class="font-display text-xl">{name}</span>
				<span class="text-sm">{number}</span>
			</div>
			{@render qr('size-24')}
		</div>
	{/if}
	<div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted-foreground">
		{@render validity()}
		{#if card.covered_until}<span>{m.card_until({ date: date(card.covered_until) })}</span>{/if}
	</div>
	<div class="flex flex-wrap gap-2">
		<Button class="flex-1" onclick={() => (open = true)}>
			<QrCodeIcon data-icon="inline-start" />
			{m.card_show_qr()}
		</Button>
		<Button
			variant="outline"
			href="/api/portal/people/{person.id}/cards/{card.code}/pdf"
			download
			aria-label={m.card_print()}
		>
			<FileDownIcon data-icon="inline-start" />
			PDF
		</Button>
	</div>
	{#if card.google_wallet}
		<!-- shortcut: pulsante della casa; prima della pubblicazione va il badge ufficiale di Google -->
		<Button variant="outline" class="w-fit" disabled={saving} onclick={saveToWallet}>
			{#if saving}<Spinner data-icon="inline-start" />{:else}<WalletIcon
					data-icon="inline-start"
				/>{/if}
			{m.card_google_wallet()}
		</Button>
		{#if walletError}<p class="text-sm text-destructive">{walletError}</p>{/if}
	{/if}
</article>

<Dialog.Root bind:open>
	<Dialog.Content class="sm:max-w-sm">
		<Dialog.Header>
			<Dialog.Title>{name}</Dialog.Title>
			<Dialog.Description>{card.entity_name} · {number}</Dialog.Description>
		</Dialog.Header>
		<div class="flex flex-col items-center gap-4">
			{@render qr('w-full max-w-72 aspect-square')}
			{@render validity()}
		</div>
	</Dialog.Content>
</Dialog.Root>
