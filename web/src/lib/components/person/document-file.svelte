<script lang="ts">
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { reload } from '#lib/reload.js';
	import FileTextIcon from '@lucide/svelte/icons/file-text';
	import PaperclipIcon from '@lucide/svelte/icons/paperclip';
	import { ApiError, UserError } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { ACCEPT, uploadFile } from '#lib/document-files.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Il file di un documento: aprirlo e, se si può, allegarlo o sostituirlo. */
	let {
		fileName,
		path,
		canUpload = true,
		variant = 'ghost'
	}: {
		fileName: string | null | undefined;
		/** Indirizzo API del file (senza `/api`), per leggere e caricare. */
		path: string;
		canUpload?: boolean;
		/** `outline` nel portale, come gli altri pulsanti delle righe dei documenti. */
		variant?: 'ghost' | 'outline';
	} = $props();

	let input = $state<HTMLInputElement | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);

	async function picked() {
		const file = input?.files?.[0];
		if (!file) return;
		busy = true;
		error = null;
		try {
			await uploadFile(path, file);
			await reload();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' ')
					: e instanceof UserError
						? e.message
						: m.error_internal();
		} finally {
			busy = false;
			if (input) input.value = '';
		}
	}
</script>

<span class={['flex flex-wrap items-center', variant === 'outline' ? 'gap-2' : 'gap-1']}>
	{#if fileName}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- file dell'API, non una pagina -->
		<Button {variant} size="sm" href="/api{path}" target="_blank" rel="noopener">
			<FileTextIcon data-icon="inline-start" />
			<span class="max-w-40 truncate">{fileName}</span>
		</Button>
	{/if}
	{#if canUpload}
		<input bind:this={input} type="file" accept={ACCEPT} class="hidden" onchange={picked} />
		<Button
			{variant}
			size="sm"
			disabled={busy}
			aria-label={fileName ? m.docs_file_replace() : m.docs_file_attach()}
			onclick={() => input?.click()}
		>
			{#if busy}<Spinner data-icon="inline-start" />{:else}<PaperclipIcon
					data-icon="inline-start"
				/>{/if}
			{fileName ? m.docs_file_replace() : m.docs_file_attach()}
		</Button>
	{/if}
	{#if error}<span class="w-full"><ErrorAlert message={error} /></span>{/if}
</span>
