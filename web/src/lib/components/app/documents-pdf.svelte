<script lang="ts">
	import { onDestroy } from 'svelte';
	import FilesIcon from '@lucide/svelte/icons/files';
	import { api, errorText, translateErrorCode, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * «Scarica PDF unico» nella barra della selezione: i documenti delle righe scelte in un solo PDF,
	 * nell'ordine dato. Il server lo prepara in background; qui si segue l'avanzamento e alla fine si
	 * vede chi è stato saltato e perché.
	 */
	let { items }: { items: Schemas['BundleItem'][] } = $props();

	let open = $state(false);
	let bundle = $state<Schemas['DocumentBundleStatus'] | null>(null);
	let error = $state<string | null>(null);
	// chiusa la finestra (o tolta la barra) non si chiede più niente
	let run = 0;
	onDestroy(() => run++);

	const file = $derived(bundle?.ready ? `/api/document-bundles/${bundle.id}/file` : null);
	const reasons = $derived(
		Object.entries(Object.groupBy(bundle?.skipped ?? [], (s) => s.reason)).map(
			([reason, rows]) => ({ reason, count: rows!.length })
		)
	);

	async function start() {
		const mine = ++run;
		open = true;
		bundle = null;
		error = null;
		try {
			const { id } = await api<Schemas['Saved']>('/document-bundles', {
				method: 'POST',
				body: { items } satisfies Schemas['DocumentBundleInput']
			});
			while (mine === run) {
				const now = await api<Schemas['DocumentBundleStatus']>(`/document-bundles/${id}`);
				if (mine !== run) return;
				bundle = now;
				if (now.status !== 'queued') return;
				await new Promise((r) => setTimeout(r, 1000));
			}
		} catch (e) {
			if (mine === run) error = errorText(e);
		}
	}
</script>

<Button size="sm" variant="outline" disabled={items.length === 0} onclick={start}>
	<FilesIcon data-icon="inline-start" />{m.bundle_action()}
</Button>

<Dialog.Root bind:open={() => open, (o) => ((open = o), o || run++)}>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto sm:max-w-lg">
		<Dialog.Header>
			<Dialog.Title>{m.bundle_title()}</Dialog.Title>
			<Dialog.Description
				>{m.bundle_hint()}
				{#if items.some((i) => i.kind === 'membership')}{m.bundle_cards()}{/if}</Dialog.Description
			>
		</Dialog.Header>
		{#if error}
			<ErrorAlert message={error} />
		{:else if bundle?.status === 'failed'}
			<ErrorAlert message={m.bundle_failed()} />
		{:else if bundle?.status === 'done'}
			<div class="flex flex-col gap-3 text-sm" role="status">
				<p class="font-medium">
					{file ? m.bundle_ready({ count: bundle.total - bundle.skipped.length }) : m.bundle_none()}
				</p>
				{#if reasons.length}
					<div class="flex flex-col gap-1">
						<p>{m.bundle_skipped({ count: bundle.skipped.length })}</p>
						<ul class="list-disc pl-5 text-muted-foreground">
							{#each reasons as r (r.reason)}
								<li>{translateErrorCode(r.reason)} ({r.count})</li>
							{/each}
						</ul>
					</div>
				{/if}
			</div>
		{:else}
			<p class="flex items-center gap-2 text-sm tabular-nums">
				<Spinner />
				{m.bundle_progress({ done: bundle?.processed ?? 0, total: bundle?.total ?? items.length })}
			</p>
		{/if}
		<Dialog.Footer>
			<Button variant="ghost" onclick={() => ((open = false), run++)}>{m.close()}</Button>
			{#if file}
				<Button variant="outline" href={file} target="_blank">{m.bundle_open()}</Button>
				<Button href={file} download>{m.bundle_download()}</Button>
			{/if}
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
