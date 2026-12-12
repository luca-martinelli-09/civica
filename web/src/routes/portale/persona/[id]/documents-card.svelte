<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import DocumentLink from '#lib/components/person/document-link.svelte';
	import DocumentFile from '#lib/components/person/document-file.svelte';
	import { ACCEPT, uploadFile } from '#lib/document-files.js';
	import { UserError } from '#lib/api.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Documenti a scadenza della persona: la famiglia registra il nuovo, la segreteria lo verifica. */
	let { person, docs }: { person: string; docs: Schemas['PortalDocuments'] } = $props();

	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const lights: Record<
		string,
		{ label: () => string; variant: 'outline' | 'secondary' | 'destructive' }
	> = {
		ok: { label: m.portal_doc_ok, variant: 'outline' },
		expiring: { label: m.portal_doc_expiring, variant: 'secondary' },
		expired: { label: m.portal_doc_expired, variant: 'destructive' }
	};
	// svelte-ignore state_referenced_locally
	let form = $state({ type: docs.types[0]?.id ?? '', issued: '', expires: '' });
	const type = $derived(docs.types.find((t) => t.id === form.type));
	let error = $state<string | null>(null);
	let busy = $state(false);
	let file = $state<FileList | undefined>();

	async function save(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			const { id } = await api<Schemas['DocumentSaved']>(`/portal/people/${person}/documents`, {
				method: 'POST',
				body: {
					document_type_id: form.type,
					issued_on: form.issued || null,
					expires_on: form.expires || null
				} satisfies Schemas['DocumentInput']
			});
			if (file?.[0]) await uploadFile(`/portal/people/${person}/documents/${id}/file`, file[0]);
			form = { ...form, issued: '', expires: '' };
			file = undefined;
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' ')
					: e instanceof UserError
						? e.message
						: m.error_internal();
		} finally {
			busy = false;
		}
	}
</script>

<Card.Root id="documenti" class="scroll-mt-20">
	<Card.Header>
		<Card.Title><h2>{m.portal_documents()}</h2></Card.Title>
		<Card.Description>{m.portal_documents_hint()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		{#if docs.documents.length}
			<ul class="flex flex-col divide-y">
				{#each docs.documents.filter((d) => d.current) as d (d.id)}
					<li class="flex flex-wrap items-center justify-between gap-2 py-2">
						<span>
							<span class="block font-medium">{d.type_name}</span>
							{#if d.expires_on}
								<span class="text-sm text-muted-foreground">
									{m.portal_doc_until({ date: date(d.expires_on) })}
								</span>
							{/if}
						</span>
						{#if d.link_url}
							<DocumentLink url={d.link_url} />
						{:else}
							<DocumentFile
								fileName={d.file_name}
								path="/portal/people/{person}/documents/{d.id}/file"
								canUpload={d.status !== 'verified'}
							/>
						{/if}
						<span class="flex gap-1">
							<Badge variant={lights[d.light]?.variant ?? 'outline'}>
								{lights[d.light]?.label() ?? d.light}
							</Badge>
							{#if d.status === 'uploaded'}
								<Badge variant="outline">{m.portal_doc_to_check()}</Badge>
							{/if}
						</span>
					</li>
				{/each}
			</ul>
		{/if}
		{#if docs.types.length}
			<form class="flex flex-col gap-3" onsubmit={save}>
				<Field.Field>
					<Field.FieldLabel for="doc-type-{person}">{m.portal_doc_new()}</Field.FieldLabel>
					<Choice
						id="doc-type-{person}"
						items={docs.types.map((t) => ({ value: t.id, label: t.name }))}
						bind:value={form.type}
					/>
				</Field.Field>
				<div class="grid grid-cols-2 gap-3">
					<Field.Field>
						<Field.FieldLabel for="doc-issued-{person}">{m.portal_doc_issued()}</Field.FieldLabel>
						<DatePicker id="doc-issued-{person}" bind:value={form.issued} />
					</Field.Field>
					{#if type?.has_expiry}
						<Field.Field>
							<Field.FieldLabel for="doc-expires-{person}"
								>{m.portal_doc_expires()}</Field.FieldLabel
							>
							<DatePicker id="doc-expires-{person}" required bind:value={form.expires} />
						</Field.Field>
					{/if}
				</div>
				<Field.Field>
					<Field.FieldLabel for="doc-file-{person}">{m.docs_file()}</Field.FieldLabel>
					<Input id="doc-file-{person}" type="file" accept={ACCEPT} bind:files={file} />
					<Field.FieldDescription>{m.docs_file_hint()}</Field.FieldDescription>
				</Field.Field>
				{#if error}<ErrorAlert message={error} />{/if}
				<Button type="submit" variant="outline" class="self-start" disabled={busy}>
					{m.portal_doc_save()}
				</Button>
			</form>
		{/if}
	</Card.Content>
</Card.Root>
