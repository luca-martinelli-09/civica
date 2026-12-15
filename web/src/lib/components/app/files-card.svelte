<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { reload } from '#lib/reload.js';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import XIcon from '@lucide/svelte/icons/x';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { ACCEPT, uploadFile } from '#lib/document-files.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Gli allegati di un bene o di un infortunio: le foto in anteprima, i PDF come collegamenti. */
	let {
		title,
		hint,
		empty,
		upload,
		path,
		files
	}: {
		title: string;
		hint: string;
		empty: string;
		/** Dove si aggiunge un file (`/assets/…/files`). */
		upload: string;
		/** Da dove si legge e si toglie (`/asset-files`). */
		path: string;
		files: Schemas['AssetFile'][];
	} = $props();

	let input = $state<HTMLInputElement | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);
	const failed = (e: unknown) =>
		e instanceof ApiError
			? [e.message, e.detail].filter(Boolean).join(' ')
			: e instanceof UserError
				? e.message
				: m.error_internal();

	async function picked() {
		const chosen = [...(input?.files ?? [])];
		if (!chosen.length) return;
		busy = true;
		error = null;
		try {
			for (const file of chosen) await uploadFile(upload, file, 'POST');
		} catch (e) {
			error = failed(e);
		} finally {
			busy = false;
			if (input) input.value = '';
			await reload();
		}
	}

	async function remove(f: Schemas['AssetFile']) {
		error = null;
		try {
			await api(`${path}/${f.id}`, { method: 'DELETE' });
			await reload();
		} catch (e) {
			error = failed(e);
		}
	}
	let ask = $state<Confirmation | null>(null);
</script>

<PageSection {title}>
	{#snippet description()}{hint}{/snippet}
	{#snippet action()}
		<input
			bind:this={input}
			type="file"
			multiple
			accept={ACCEPT}
			class="hidden"
			onchange={picked}
		/>
		<Button size="sm" variant="outline" disabled={busy} onclick={() => input?.click()}>
			{#if busy}<Spinner data-icon="inline-start" />{:else}<PlusIcon
					data-icon="inline-start"
				/>{/if}
			{m.inventory_files_add()}
		</Button>
	{/snippet}
	{#if error}<ErrorAlert message={error} />{/if}
	{#if files.length}
		<ul class="grid grid-cols-2 gap-3 sm:grid-cols-3">
			{#each files as f (f.id)}
				<li class="group relative overflow-hidden rounded-md border">
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- file dell'API -->
					<a href="/api{path}/{f.id}" target="_blank" rel="noopener" class="block">
						{#if f.content_type.startsWith('image/') && f.content_type !== 'image/heic'}
							<img
								src="/api{path}/{f.id}"
								alt={f.file_name}
								loading="lazy"
								class="aspect-square w-full object-cover"
							/>
						{:else}
							<span
								class="flex aspect-square flex-col items-center justify-center gap-2 p-2 text-center text-xs text-muted-foreground"
							>
								<FileTextIcon class="size-8" />
								<span class="line-clamp-2 break-all">{f.file_name}</span>
							</span>
						{/if}
					</a>
					<Button
						variant="secondary"
						size="icon"
						class="absolute top-1 right-1 size-7"
						aria-label={m.inventory_file_remove({ name: f.file_name })}
						onclick={() =>
							(ask = {
								title: m.inventory_file_remove({ name: f.file_name }),
								run: () => remove(f)
							})}
					>
						<XIcon />
					</Button>
				</li>
			{/each}
		</ul>
	{:else}
		<EmptyState compact title={empty} />
	{/if}
</PageSection>

<ConfirmDialog bind:confirmation={ask} />
