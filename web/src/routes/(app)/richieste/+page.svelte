<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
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

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.req_title()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.req_description()}</p>
</header>

{#if error}<ErrorAlert message={error} />{/if}

<Card.Root>
	<Card.Content>
		{#if data.requests.length === 0}
			<p class="text-sm text-muted-foreground">{m.req_none()}</p>
		{:else}
			<ul class="flex flex-col divide-y">
				{#each data.requests as r (r.id)}
					<li class="flex flex-wrap items-center gap-2 py-3 text-sm">
						<span class="flex-1">
							<span class="block font-medium"
								>{r.person_name}{r.offer_name ? ` · ${r.offer_name}` : ''}</span
							>
							<span class="text-muted-foreground">
								{r.kind === 'tax_summary'
									? m.req_kind_tax({ year: r.year ?? '' })
									: m.req_kind_attendance()} · {when(r.created_at)}{r.purpose
									? ` · ${r.purpose}`
									: ''}{r.rejection_reason ? ` · ${r.rejection_reason}` : ''}
							</span>
						</span>
						<Badge
							variant={r.status === 'requested'
								? 'default'
								: r.status === 'rejected'
									? 'destructive'
									: 'secondary'}
						>
							{statuses[r.status]?.() ?? r.status}
						</Badge>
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
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
</Card.Root>

<FormDialog bind:open title={m.req_reject()} onsubmit={reject}>
	<Field.Field>
		<Field.FieldLabel for="rq-reason">{m.req_reason()}</Field.FieldLabel>
		<Input id="rq-reason" required bind:value={reason} />
		<Field.FieldDescription>{m.req_reason_hint()}</Field.FieldDescription>
	</Field.Field>
</FormDialog>
