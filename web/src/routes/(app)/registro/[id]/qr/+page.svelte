<script lang="ts">
	import { resolve } from '$app/paths';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { dateTime, time } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Il QR della lezione a schermo intero: cambia da solo ogni pochi minuti. */
	let { data }: PageProps = $props();
	const o = $derived(data.detail.occurrence);
	let code = $state<Schemas['LessonCheckinCode'] | null>(null);
	let error = $state<string | null>(null);
	async function refresh() {
		try {
			code = await api<Schemas['LessonCheckinCode']>(`/occurrences/${o.id}/checkin-code`);
			error = null;
		} catch (e) {
			error = errorText(e);
		}
	}
	// ogni 15 secondi: codice nuovo e quante presenze sono arrivate
	$effect(() => {
		refresh();
		const timer = setInterval(refresh, 15_000);
		return () => clearInterval(timer);
	});
</script>

<svelte:head><title>{m.qr_show()} · {o.offer_name} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.qr_title()}
	description={`${o.offer_name} · ${dateTime(o.starts_at)}–${time(o.ends_at)}`}
	crumbs={[
		{ label: m.register_title(), href: resolve('/(app)/registro') },
		{ label: o.offer_name, href: resolve('/(app)/registro/[id]', { id: o.id }) }
	]}
	current={m.qr_show()}
/>

<div class="flex flex-col items-center gap-6 text-center">
	{#if error}
		<div class="flex w-full max-w-xl flex-col gap-3">
			<ErrorAlert message={error} />
			<p class="text-sm text-muted-foreground">{m.qr_closed()}</p>
		</div>
	{/if}
	{#if code}
		<!-- su fondo bianco anche col tema scuro, o le fotocamere non lo leggono -->
		<img
			class="aspect-square w-full max-w-[min(32rem,60vh)] rounded-xl bg-white p-4 ring-1 ring-foreground/10"
			src="data:image/svg+xml,{encodeURIComponent(code.qr_svg)}"
			alt={m.qr_alt()}
		/>
		<p class="max-w-prose text-sm text-muted-foreground">{m.qr_hint()}</p>
		<p class="text-lg font-medium tabular-nums" aria-live="polite">
			{m.qr_count({ count: code.checked_in })}
		</p>
	{:else if !error}
		<Spinner />
	{/if}
</div>
