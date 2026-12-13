<script lang="ts">
	import { api, errorText, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { date as day } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** I beni in consegna alla famiglia (cosa, da quando, fino a quando, la cauzione) e le richieste
	 * di un bene alla segreteria, con l'esito. */
	let loans = $state<Schemas['Loan'][]>([]);
	let requests = $state<Schemas['LoanRequest'][]>([]);
	let categories = $state<Schemas['RequestableCategory'][]>([]);
	let family = $state<Schemas['PortalPerson'][]>([]);
	let asking = $state(false);
	let form = $state({ person: '', category: '', note: '' });
	let error = $state<string | null>(null);
	let busy = $state(false);

	async function load() {
		[loans, requests, categories, family] = await Promise.all([
			api<Schemas['Loan'][]>('/portal/asset-loans'),
			api<Schemas['LoanRequest'][]>('/portal/loan-requests'),
			api<Schemas['RequestableCategory'][]>('/portal/asset-categories'),
			api<Schemas['PortalPerson'][]>('/portal/family')
		]);
	}
	let loadError = $state<string | null>(null);
	$effect(() => {
		loadError = null;
		load().catch((e) => {
			// senza il permesso la card non c'è; un altro errore si dice
			if (e instanceof ApiError && e.status === 403) loans = [];
			else loadError = errorText(e);
		});
	});

	function open() {
		form = { person: family[0]?.id ?? '', category: categories[0]?.code ?? '', note: '' };
		error = null;
		asking = true;
	}
	async function send(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = null;
		try {
			await api('/portal/loan-requests', {
				method: 'POST',
				body: {
					person_id: form.person,
					category: form.category,
					note: form.note || null
				} satisfies Schemas['LoanRequestInput']
			});
			asking = false;
			await load();
		} catch (err) {
			error =
				err instanceof ApiError
					? [err.message, err.detail].filter(Boolean).join(' ')
					: m.error_internal();
		} finally {
			busy = false;
		}
	}
	const statuses: Record<string, () => string> = {
		open: m.loan_request_open,
		fulfilled: m.loan_request_fulfilled,
		rejected: m.loan_request_rejected
	};
</script>

{#if loadError}<ErrorAlert message={loadError} />{/if}
{#if loans.length || requests.length || categories.length}
	<section class="flex flex-col gap-3">
		<h2 class="type-section">{m.loan_portal_title()}</h2>
		<Card.Root class="py-0">
			<ul class="flex flex-col divide-y text-sm">
				{#each loans as l (l.id)}
					<li class="flex flex-col px-4 py-3">
						<span class="font-medium">
							{l.quantity > 1 ? `${l.quantity} × ` : ''}{l.item}{l.code ? ` · ${l.code}` : ''}
						</span>
						<span class="text-muted-foreground">
							{l.holder_name} · {l.kind_label} · {m.loan_since({ date: day(l.starts_on) })}
							{l.due_on ? ` · ${m.loan_until({ date: day(l.due_on) })}` : ''}
							{l.deposit_cents
								? ` · ${m.loan_deposit_short({ amount: money(l.deposit_cents) })}`
								: ''}
						</span>
					</li>
				{/each}
				{#each requests as r (r.id)}
					<li class="flex flex-wrap items-center gap-2 px-4 py-3">
						<span class="flex flex-1 flex-col">
							<span class="font-medium">{m.loan_request_for({ category: r.category_name })}</span>
							<span class="text-muted-foreground">
								{r.person_name} · {day(r.created_at)}{r.decision_note
									? ` · ${r.decision_note}`
									: ''}
							</span>
						</span>
						<Badge variant={r.status === 'rejected' ? 'destructive' : 'outline'}>
							{statuses[r.status]?.() ?? r.status}
						</Badge>
					</li>
				{/each}
				{#if categories.length}
					<li class="px-4 py-3">
						{#if asking}
							<form class="flex flex-col gap-3" onsubmit={send}>
								<Field.FieldGroup>
									<div class="grid gap-3 sm:grid-cols-2">
										<Field.Field>
											<Field.FieldLabel for="lr-person">{m.portal_events_for()}</Field.FieldLabel>
											<Choice
												id="lr-person"
												items={family.map((p) => ({
													value: p.id,
													label: `${p.first_name} ${p.last_name}`
												}))}
												bind:value={form.person}
											/>
										</Field.Field>
										<Field.Field>
											<Field.FieldLabel for="lr-category">{m.loan_request_what()}</Field.FieldLabel>
											<Choice
												id="lr-category"
												items={categories.map((c) => ({ value: c.code, label: c.name }))}
												bind:value={form.category}
											/>
										</Field.Field>
									</div>
									<Field.Field>
										<Field.FieldLabel for="lr-note">{m.loan_request_note()}</Field.FieldLabel>
										<Textarea id="lr-note" rows={2} maxlength={1000} bind:value={form.note} />
									</Field.Field>
								</Field.FieldGroup>
								{#if error}<ErrorAlert message={error} />{/if}
								<div class="flex gap-2">
									<Button type="submit" disabled={busy || !form.person || !form.category}>
										{m.loan_request_send()}
									</Button>
									<Button variant="ghost" onclick={() => (asking = false)}>
										{m.estimate_cancel_edit()}
									</Button>
								</div>
							</form>
						{:else}
							<Button variant="outline" size="sm" onclick={open}>{m.loan_request_ask()}</Button>
						{/if}
					</li>
				{/if}
			</ul>
		</Card.Root>
	</section>
{/if}
