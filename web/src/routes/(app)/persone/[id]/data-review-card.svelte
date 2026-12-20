<script lang="ts">
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import { api, type Schemas } from '#lib/api.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { dateTime } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Le richieste alla persona di rivedere i dati nel portale: chiederne una (con il motivo, che la
	 * persona legge), correggerla o toglierla finché è aperta; le confermate restano come storico.
	 */
	let { person, reviews }: { person: Schemas['Person']; reviews: Schemas['DataReviews'] } =
		$props();

	type R = Schemas['DataReview'];
	const open = $derived(reviews.items.find((r) => !r.completed_at));
	const writable = $derived(!person.deleted_at && !person.merged_into_person_id);

	let dialog = $state(false);
	let editing = $state<R | null>(null);
	let reason = $state('');
	// l'avviso è facoltativo e solo per una richiesta nuova; il messaggio finale dice se è partito
	let notify = $state(false);
	let done = $state<string | undefined>();
	function ask(r: R | null) {
		editing = r;
		reason = r?.reason ?? '';
		notify = false;
		done = undefined;
		dialog = true;
	}
	const path = $derived(`/persons/${person.id}/data-reviews`);
	async function save() {
		if (editing) {
			await api(`${path}/${editing.id}`, {
				method: 'PATCH',
				body: { reason } satisfies Schemas['DataReviewInput']
			});
			return;
		}
		const created = await api<Schemas['DataReviewCreated']>(path, {
			method: 'POST',
			body: { reason, notify } satisfies Schemas['NewDataReviewInput']
		});
		if (notify) done = created.notified ? m.data_review_notified() : m.data_review_not_notified();
	}
</script>

<PageSection title={m.data_review_title()}>
	{#snippet description()}{m.data_review_hint()}{/snippet}
	{#snippet action()}
		{#if writable && !open}
			<Button size="sm" variant="outline" onclick={() => ask(null)}
				>{m.data_review_request()}</Button
			>
		{/if}
	{/snippet}
	<div class="flex flex-col gap-3">
		{#if !reviews.reachable}
			<Alert.Root>
				<TriangleAlertIcon />
				<Alert.Title>{m.data_review_unreachable()}</Alert.Title>
				<Alert.Description>{m.data_review_unreachable_hint()}</Alert.Description>
			</Alert.Root>
		{/if}
		{#if reviews.items.length === 0}
			<EmptyState compact title={m.data_review_empty()} />
		{:else}
			<ul class="-my-2 flex flex-col divide-y">
				{#each reviews.items as r (r.id)}
					<li class="flex items-start gap-3 py-3">
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<p class="text-sm break-words whitespace-pre-line">{r.reason}</p>
							<p class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
								{#if r.completed_at}
									<Badge variant="secondary">{m.data_review_confirmed()}</Badge>
									{r.completed_by
										? m.data_review_confirmed_by({
												date: dateTime(r.completed_at),
												name: r.completed_by
											})
										: dateTime(r.completed_at)}
								{:else}
									<Badge variant="outline">{m.data_review_open()}</Badge>
								{/if}
								<span>
									{r.created_by
										? m.data_review_asked_by({ date: dateTime(r.created_at), name: r.created_by })
										: m.data_review_asked({ date: dateTime(r.created_at) })}
								</span>
							</p>
						</div>
						{#if writable && !r.completed_at}
							<RowMenu
								name={m.data_review_title()}
								actions={[{ label: m.edit(), onselect: () => ask(r) }]}
								remove={{ run: () => api(`${path}/${r.id}`, { method: 'DELETE' }) }}
							/>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</div>
</PageSection>

<FormDialog
	bind:open={dialog}
	title={editing ? m.data_review_edit() : m.data_review_request()}
	description={`${person.first_name} ${person.last_name}`}
	doneMessage={done}
	onsubmit={save}
>
	<Field.Field>
		<Field.FieldLabel for="data-review-reason">{m.data_review_reason()}</Field.FieldLabel>
		<Textarea
			id="data-review-reason"
			name="reason"
			required
			maxlength={1000}
			rows={4}
			bind:value={reason}
		/>
		<Field.FieldDescription>{m.data_review_reason_hint()}</Field.FieldDescription>
	</Field.Field>
	{#if !editing}
		<Field.Field orientation="horizontal">
			<Checkbox id="data-review-notify" bind:checked={notify} />
			<Field.FieldContent>
				<Field.FieldLabel for="data-review-notify" class="font-normal"
					>{m.data_review_notify()}</Field.FieldLabel
				>
				<Field.FieldDescription>{m.data_review_notify_hint()}</Field.FieldDescription>
			</Field.FieldContent>
		</Field.Field>
	{/if}
</FormDialog>
