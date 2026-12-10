<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Richieste di documenti dal portale: si approvano (nasce l'attestato) o si respingono. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);
	const when = (d: string) =>
		new Date(d).toLocaleString(getLocale(), { dateStyle: 'medium', timeStyle: 'short' });
	const statuses: Record<string, () => string> = {
		requested: m.req_status_requested,
		approved: m.req_status_approved,
		rejected: m.req_status_rejected
	};
	async function approve(id: string) {
		error = null;
		try {
			await api(`/document-requests/${id}/decision`, {
				method: 'POST',
				body: { approve: true, reason: null } satisfies Schemas['DocumentRequestDecision']
			});
			await invalidateAll();
		} catch (e) {
			error =
				e instanceof ApiError
					? [e.message, e.detail].filter(Boolean).join(' · ')
					: m.error_internal();
		}
	}
	let rejecting = $state('');
	let open = $state(false);
	let reason = $state('');
	const reject = () =>
		api(`/document-requests/${rejecting}/decision`, {
			method: 'POST',
			body: { approve: false, reason } satisfies Schemas['DocumentRequestDecision']
		});
</script>

<svelte:head><title>{m.req_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.req_title()} count={data.requests.length} description={m.req_description()} />

{#if error}<ErrorAlert message={error} />{/if}

<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
{#if data.requests.length === 0}
	<p class="text-sm text-muted-foreground">{m.req_none()}</p>
{:else}
	<Table.Root>
		<Table.Header>
			<Table.Row>
				<Table.Head>{m.gov_person()}</Table.Head>
				<Table.Head>{m.req_kind()}</Table.Head>
				<Table.Head>{m.req_date()}</Table.Head>
				<Table.Head>{m.req_status()}</Table.Head>
				<Table.Head></Table.Head>
			</Table.Row>
		</Table.Header>
		<Table.Body>
			{#each data.requests as r (r.id)}
				<Table.Row>
					<Table.Cell>
						<a
							class="font-medium underline-offset-2 hover:underline"
							href={`${resolve('/(app)/persone/[id]', { id: r.person_id })}?sezione=documenti`}
							>{r.person_name}</a
						>
					</Table.Cell>
					<Table.Cell class="whitespace-normal">
						<span class="flex flex-col">
							<span
								>{r.kind === 'tax_summary'
									? m.req_kind_tax({ year: r.year ?? '' })
									: m.req_kind_attendance()}{r.offer_name ? ` · ${r.offer_name}` : ''}</span
							>
							{#if r.purpose || r.rejection_reason}
								<span class="text-xs text-muted-foreground"
									>{[r.purpose, r.rejection_reason].filter(Boolean).join(' · ')}</span
								>
							{/if}
						</span>
					</Table.Cell>
					<Table.Cell class="text-muted-foreground">{when(r.created_at)}</Table.Cell>
					<Table.Cell>
						<Badge
							variant={r.status === 'requested'
								? 'default'
								: r.status === 'rejected'
									? 'destructive'
									: 'secondary'}
						>
							{statuses[r.status]?.() ?? r.status}
						</Badge>
					</Table.Cell>
					<Table.Cell class="text-right">
						{#if r.status === 'requested'}
							<Button size="sm" onclick={() => approve(r.id)}>{m.req_approve()}</Button>
							<Button
								size="sm"
								variant="ghost"
								onclick={() => ((rejecting = r.id), (reason = ''), (open = true))}
							>
								{m.req_reject()}
							</Button>
						{:else if r.issued_document_id}
							<Button
								size="sm"
								variant="outline"
								href={`/api/issued-documents/${r.issued_document_id}/pdf`}
								download
							>
								<FileDownIcon data-icon="inline-start" />
								{m.req_download()}
							</Button>
						{/if}
					</Table.Cell>
				</Table.Row>
			{/each}
		</Table.Body>
	</Table.Root>
{/if}

<FormDialog bind:open title={m.req_reject()} onsubmit={reject}>
	<Field.Field>
		<Field.FieldLabel for="rq-reason">{m.req_reason()}</Field.FieldLabel>
		<Input id="rq-reason" required bind:value={reason} />
		<Field.FieldDescription>{m.req_reason_hint()}</Field.FieldDescription>
	</Field.Field>
</FormDialog>
