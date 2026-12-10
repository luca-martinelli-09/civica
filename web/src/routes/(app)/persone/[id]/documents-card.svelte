<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import CheckIcon from '@lucide/svelte/icons/check';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import DocumentLink from '#lib/components/person/document-link.svelte';
	import DocumentFile from '#lib/components/person/document-file.svelte';
	import DocumentLight from '#lib/components/person/document-light.svelte';
	import { ACCEPT, uploadFile } from '#lib/document-files.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	let { personId, documents }: { personId: string; documents: Schemas['PersonDocument'][] } =
		$props();

	let open = $state(false);
	let types = $state<Schemas['DocumentType'][]>([]);
	let error = $state<string | null>(null);
	let form = $state({ type: '', issued: '', expires: '', issuer: '', link: '', hidden: false });
	let file = $state<FileList | undefined>();
	const chosen = $derived(types.find((t) => t.id === form.type));
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	async function add() {
		error = null;
		try {
			types = (await api<Schemas['DocumentType'][]>('/document-types')).filter((t) => t.active);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
			return;
		}
		form = {
			type: types[0]?.id ?? '',
			issued: '',
			expires: '',
			issuer: '',
			link: '',
			hidden: false
		};
		file = undefined;
		created = null;
		open = true;
	}

	let created = $state<string | null>(null);

	async function save() {
		const link = form.link.trim();
		if (link && file?.[0]) throw new UserError(m.docs_file_or_link());
		// Il documento creato resta fra un tentativo e l'altro: un nuovo invio non lo duplica.
		created ??= (
			await api<Schemas['DocumentSaved']>(`/persons/${personId}/documents`, {
				method: 'POST',
				body: {
					document_type_id: form.type,
					issued_on: form.issued || null,
					expires_on: form.expires || null,
					attrs: form.issuer ? { issuer: form.issuer } : {}
				} satisfies Schemas['DocumentInput']
			})
		).id;
		try {
			if (link || form.hidden) await put(created, link, form.hidden);
			if (file?.[0]) await uploadFile(`/documents/${created}/file`, file[0]);
		} catch (e) {
			await invalidateAll(); // il documento esiste già: la lista lo mostra
			throw e;
		}
	}

	async function put(id: string, link: string, hidden: boolean) {
		await api(`/documents/${id}`, {
			method: 'PUT',
			body: { link_url: link || null, portal_hidden: hidden } satisfies Schemas['DocumentUpdate']
		});
	}

	let editing = $state<Schemas['PersonDocument'] | null>(null);
	let editOpen = $state(false);
	let edit = $state({ link: '', hidden: false });
	function startEdit(d: Schemas['PersonDocument']) {
		edit = { link: d.link_url ?? '', hidden: d.portal_hidden };
		editing = d;
		editOpen = true;
	}

	async function act(path: string, method: string) {
		error = null;
		try {
			await api(path, { method });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.docs_title()}</h2></Card.Title>
		{#if documents.length === 0}<Card.Description>{m.docs_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if documents.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each documents as d (d.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!d.current}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{d.type_name}</span>
							<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
								{#if d.current}<DocumentLight light={d.light} />{/if}
								{#if d.status === 'verified'}<Badge variant="secondary">{m.docs_verified()}</Badge
									>{/if}
								{#if d.portal_hidden}<Badge variant="outline">{m.docs_hidden()}</Badge>{/if}
								{#if d.expires_on}<span>{m.docs_expires({ date: date(d.expires_on) })}</span>{/if}
								{#if (d.attrs as Record<string, string>)?.issuer}
									<span>· {(d.attrs as Record<string, string>).issuer}</span>
								{/if}
							</div>
						</div>
						{#if d.link_url}
							<DocumentLink url={d.link_url} />
						{:else}
							<DocumentFile fileName={d.file_name} path="/documents/{d.id}/file" />
						{/if}
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.docs_edit({ name: d.type_name })}
							onclick={() => startEdit(d)}
						>
							<PencilIcon />
						</Button>
						{#if d.status !== 'verified'}
							<Button
								variant="ghost"
								size="icon"
								aria-label={m.docs_verify({ name: d.type_name })}
								onclick={() => act(`/documents/${d.id}/verify`, 'POST')}
							>
								<CheckIcon />
							</Button>
						{/if}
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.docs_remove({ name: d.type_name })}
							onclick={() => act(`/documents/${d.id}`, 'DELETE')}
						>
							<Trash2Icon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={add}>
			<PlusIcon data-icon="inline-start" />
			{m.docs_add()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={m.docs_add()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="doc-type">{m.docs_type()}</Field.FieldLabel>
			<Choice
				id="doc-type"
				items={types.map((t) => ({ value: t.id, label: t.name }))}
				disabled={!!created}
				bind:value={form.type}
			/>
			{#if types.length === 0}<Field.FieldDescription>{m.docs_no_types()}</Field.FieldDescription
				>{/if}
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="doc-issued">{m.docs_issued()}</Field.FieldLabel>
				<DatePicker id="doc-issued" disabled={!!created} bind:value={form.issued} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="doc-expires">{m.docs_expiry()}</Field.FieldLabel>
				<DatePicker
					id="doc-expires"
					required={chosen?.has_expiry}
					disabled={!!created}
					bind:value={form.expires}
				/>
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="doc-issuer">{m.docs_issuer()}</Field.FieldLabel>
			<Input id="doc-issuer" disabled={!!created} bind:value={form.issuer} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="doc-file">{m.docs_file()}</Field.FieldLabel>
			<Input id="doc-file" type="file" accept={ACCEPT} bind:files={file} />
			<Field.FieldDescription>{m.docs_file_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="doc-link">{m.docs_link()}</Field.FieldLabel>
			<Input id="doc-link" type="url" placeholder="https://…" bind:value={form.link} />
			<Field.FieldDescription>{m.docs_link_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="doc-hidden" bind:checked={form.hidden} />
			<Field.FieldLabel for="doc-hidden" class="font-normal"
				>{m.docs_portal_hidden()}</Field.FieldLabel
			>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={editOpen}
	title={editing ? m.docs_edit({ name: editing.type_name }) : ''}
	onsubmit={() => put(editing!.id, edit.link.trim(), edit.hidden)}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="doc-link-edit">{m.docs_link()}</Field.FieldLabel>
			<Input id="doc-link-edit" type="url" placeholder="https://…" bind:value={edit.link} />
			<Field.FieldDescription>{m.docs_link_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="doc-hidden-edit" bind:checked={edit.hidden} />
			<Field.FieldLabel for="doc-hidden-edit" class="font-normal"
				>{m.docs_portal_hidden()}</Field.FieldLabel
			>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
