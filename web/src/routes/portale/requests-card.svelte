<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { api, errorText, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { date as day } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Attestati di frequenza: si chiedono qui, la segreteria li approva e il PDF compare. */
	let data = $state<Schemas['PortalRequests']>({ requests: [], enrollments: [], people: [] });
	const load = async () => {
		data = await api<Schemas['PortalRequests']>('/portal/document-requests');
	};
	let loadError = $state<string | null>(null);
	$effect(() => {
		loadError = null;
		load().catch((e) => {
			// senza il permesso la card non c'è; un altro errore si dice
			if (e instanceof ApiError && e.status === 403)
				data = { requests: [], enrollments: [], people: [] };
			else loadError = errorText(e);
		});
	});
	const statuses: Record<string, () => string> = {
		requested: m.req_status_requested,
		approved: m.req_status_approved,
		rejected: m.req_status_rejected
	};

	let open = $state(false);
	const lastYear = new Date().getFullYear() - 1;
	let form = $state({
		kind: 'attendance_certificate',
		enrollment: '',
		purpose: '',
		year: lastYear,
		payer: ''
	});
	const submit = async () => {
		const tax = form.kind === 'tax_summary';
		await api('/portal/document-requests', {
			method: 'POST',
			body: {
				kind: form.kind,
				enrollment_id: tax ? null : form.enrollment,
				year: tax ? form.year : null,
				person_id: tax ? form.payer || null : null,
				purpose: tax ? null : form.purpose || null
			} satisfies Schemas['DocumentRequestInput']
		});
		await load();
	};
	function start() {
		form = {
			kind: data.enrollments.length ? 'attendance_certificate' : 'tax_summary',
			enrollment: data.enrollments[0]?.enrollment_id ?? '',
			purpose: '',
			year: lastYear,
			// gli incassi possono essere a nome di chi accede o del figlio: si sceglie chi ha pagato
			payer: data.people.find((p) => p.relation === 'self')?.id ?? ''
		};
		open = true;
	}
</script>

{#if loadError}<ErrorAlert message={loadError} />{/if}
<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.req_portal_title()}</h2></Card.Title>
		<Card.Description>{m.req_portal_hint()}</Card.Description>
		<Card.Action>
			<Button size="sm" variant="outline" onclick={start}>{m.req_new()}</Button>
		</Card.Action>
	</Card.Header>
	{#if data.requests.length}
		<Card.Content>
			<ul class="flex flex-col divide-y">
				{#each data.requests as r (r.id)}
					<li class="flex flex-wrap items-center gap-2 py-2 text-sm">
						<span class="flex-1">
							<span class="block font-medium"
								>{r.kind === 'tax_summary'
									? m.req_kind_tax({ year: r.year ?? '' })
									: [r.person_name, r.offer_name].filter(Boolean).join(' · ')}</span
							>
							<span class="text-muted-foreground">
								{day(r.created_at)}{r.purpose ? ` · ${r.purpose}` : ''}{r.rejection_reason
									? ` · ${r.rejection_reason}`
									: ''}
							</span>
						</span>
						<Badge variant={r.status === 'rejected' ? 'destructive' : 'secondary'}>
							{statuses[r.status]?.() ?? r.status}
						</Badge>
						{#if r.issued_document_id}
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
		</Card.Content>
	{/if}
</Card.Root>

<FormDialog
	bind:open
	title={m.req_new()}
	description={form.kind === 'tax_summary' ? undefined : m.req_new_hint()}
	onsubmit={submit}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="rq-kind">{m.req_kind()}</Field.FieldLabel>
			<Choice
				id="rq-kind"
				items={[
					...(data.enrollments.length
						? [{ value: 'attendance_certificate', label: m.req_kind_attendance() }]
						: []),
					{ value: 'tax_summary', label: m.req_kind_tax_choice() }
				]}
				bind:value={form.kind}
			/>
		</Field.Field>
		{#if form.kind === 'tax_summary'}
			{#if data.people.length > 1}
				<Field.Field>
					<Field.FieldLabel for="rq-payer">{m.req_payer()}</Field.FieldLabel>
					<Choice
						id="rq-payer"
						items={data.people.map((p) => ({
							value: p.id,
							label: `${p.first_name} ${p.last_name}`
						}))}
						bind:value={form.payer}
					/>
				</Field.Field>
			{/if}
			<Field.Field>
				<Field.FieldLabel for="rq-year">{m.req_year()}</Field.FieldLabel>
				<Choice
					id="rq-year"
					items={[lastYear + 1, lastYear, lastYear - 1, lastYear - 2].map((y) => ({
						value: String(y),
						label: String(y)
					}))}
					bind:value={() => String(form.year), (v) => (form.year = Number(v))}
				/>
				<Field.FieldDescription>{m.req_tax_hint()}</Field.FieldDescription>
			</Field.Field>
		{:else}
			<Field.Field>
				<Field.FieldLabel for="rq-enrollment">{m.req_enrollment()}</Field.FieldLabel>
				<Choice
					id="rq-enrollment"
					items={data.enrollments.map((e) => ({
						value: e.enrollment_id,
						label: `${e.person_name} · ${e.offer_name}`
					}))}
					bind:value={form.enrollment}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rq-purpose">{m.req_purpose()}</Field.FieldLabel>
				<Input id="rq-purpose" placeholder={m.req_purpose_example()} bind:value={form.purpose} />
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
