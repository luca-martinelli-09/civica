<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { categoryName } from '#lib/membership.js';

	/** Strumenti per il consiglio: ratifiche delle ammissioni al pagamento e morosità proposta. */
	let {
		toRatify,
		lapsing,
		comingOfAge,
		types,
		onopen
	}: {
		toRatify: Schemas['Member'][];
		lapsing: Schemas['Member'][];
		comingOfAge: Schemas['ComingOfAge'][];
		types: Schemas['MembershipType'][];
		onopen: (id: string) => void;
	} = $props();

	let selected = $state<string[]>([]);
	let ref = $state('');
	let on = $state(new Date().toISOString().slice(0, 10));
	let error = $state<string | null>(null);
	const date = (iso: string | null | undefined) =>
		iso ? new Date(iso).toLocaleDateString(getLocale()) : '—';

	async function promote(c: Schemas['ComingOfAge']) {
		error = null;
		try {
			await api(`/memberships/${c.membership_id}/category`, {
				method: 'PUT',
				body: { category: c.proposed_category } satisfies Schemas['CategoryChange']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	async function ratify() {
		error = null;
		try {
			await api('/memberships/ratification', {
				method: 'POST',
				body: {
					membership_ids: selected,
					ratified_on: on,
					decision_ref: ref
				} satisfies Schemas['Ratification']
			});
			selected = [];
			ref = '';
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

{#if toRatify.length > 0}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.ratify_title()}</h2></Card.Title>
			<Card.Description>{m.ratify_description()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-3">
			<ul class="flex flex-col divide-y rounded-md border">
				{#each toRatify as s (s.id)}
					<li class="flex items-center gap-3 px-3 py-2">
						<Checkbox
							id="ratify-{s.id}"
							checked={selected.includes(s.id)}
							onCheckedChange={(v) =>
								(selected = v ? [...selected, s.id] : selected.filter((x) => x !== s.id))}
						/>
						<label for="ratify-{s.id}" class="flex-1 text-sm">
							{s.member_number} · {s.last_name}
							{s.first_name}
							<span class="text-muted-foreground">· {date(s.admitted_on)}</span>
						</label>
					</li>
				{/each}
			</ul>
			<div class="grid gap-3 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="ratify-ref">{m.apps_ref()}</Field.FieldLabel>
					<Input id="ratify-ref" bind:value={ref} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="ratify-on">{m.apps_decided_on()}</Field.FieldLabel>
					<Input id="ratify-on" type="date" bind:value={on} />
				</Field.Field>
			</div>
			{#if error}<ErrorAlert message={error} />{/if}
		</Card.Content>
		<Card.Footer>
			<Button disabled={selected.length === 0 || !ref.trim()} onclick={ratify}>
				{m.ratify_submit()}
			</Button>
		</Card.Footer>
	</Card.Root>
{/if}

{#if lapsing.length > 0}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.lapsing_title()}</h2></Card.Title>
			<Card.Description>{m.lapsing_description()}</Card.Description>
		</Card.Header>
		<Card.Content>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each lapsing as s (s.id)}
					<li>
						<button
							type="button"
							class="flex w-full items-center gap-3 px-3 py-2 text-left text-sm hover:bg-muted"
							onclick={() => onopen(s.id)}
						>
							<span class="flex-1">{s.member_number} · {s.last_name} {s.first_name}</span>
							<span class="text-muted-foreground">
								{s.status_label ?? s.status_code} · {m.members_covered()}
								{date(s.covered_until)}
							</span>
						</button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}

{#if comingOfAge.length > 0}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.coming_title()}</h2></Card.Title>
			<Card.Description>{m.coming_description()}</Card.Description>
		</Card.Header>
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each comingOfAge as c (c.membership_id)}
					<li class="flex flex-wrap items-center gap-3 px-3 py-2 text-sm">
						<button
							type="button"
							class="flex-1 text-left hover:underline"
							onclick={() => onopen(c.membership_id)}
						>
							{c.member_number} · {c.last_name}
							{c.first_name}
							<span class="text-muted-foreground"
								>· {date(c.birth_date)} · {categoryName(types, c.category)}</span
							>
						</button>
						<Button size="sm" variant="outline" onclick={() => promote(c)}>
							{m.coming_change({ category: categoryName(types, c.proposed_category) })}
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
{/if}
