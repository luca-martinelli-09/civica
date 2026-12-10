<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Le richieste di un bene arrivate dal portale: evase (dopo la consegna) o rifiutate. */
	let { requests }: { requests: Schemas['LoanRequest'][] } = $props();
	let notes = $state<Record<string, string>>({});
	let error = $state<string | null>(null);

	async function decide(r: Schemas['LoanRequest'], status: 'fulfilled' | 'rejected') {
		error = null;
		try {
			await api(`/loan-requests/${r.id}/decision`, {
				method: 'POST',
				body: { status, note: notes[r.id] || null } satisfies Schemas['LoanRequestDecision']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- le schede vengono da resolve(), più la sezione -->

{#if requests.length}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.loan_requests_title()}</h2></Card.Title>
			<Card.Description>{m.loan_requests_hint()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y text-sm">
				{#each requests as r (r.id)}
					<li class="flex flex-col gap-2 py-2 first:pt-0 last:pb-0">
						<span>
							<a
								class="font-medium underline-offset-2 hover:underline"
								href={`${resolve('/(app)/persone/[id]', { id: r.person_id })}?sezione=inventario`}
								>{r.person_name}</a
							>
							· {r.category_name} · {day(r.created_at)}
						</span>
						{#if r.note}<span class="text-muted-foreground">{r.note}</span>{/if}
						<div class="flex flex-wrap items-center gap-2">
							<Input
								class="min-w-48 flex-1"
								aria-label={m.loan_requests_answer()}
								placeholder={m.loan_requests_answer()}
								bind:value={notes[r.id]}
							/>
							<Button size="sm" onclick={() => decide(r, 'fulfilled')}>
								{m.loan_requests_fulfil()}
							</Button>
							<Button size="sm" variant="ghost" onclick={() => decide(r, 'rejected')}>
								{m.loan_requests_reject()}
							</Button>
						</div>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}
