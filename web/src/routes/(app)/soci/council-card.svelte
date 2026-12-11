<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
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
	const ratifyColumns: Column<Schemas['Member']>[] = [
		{ label: m.council_col_number(), cell: ratifyNumber, from: 'lg' },
		{ label: m.members_person(), cell: ratifyName, primary: true },
		{ label: m.council_col_admitted(), cell: ratifyAdmitted }
	];
	const comingColumns: Column<Schemas['ComingOfAge']>[] = [
		{ label: m.members_person(), cell: comingName, primary: true },
		{ label: m.council_col_birth(), cell: comingBirth },
		{ label: m.members_category(), cell: comingCategory, from: 'lg' }
	];
</script>

{#snippet ratifyNumber(s: Schemas['Member'])}{s.member_number}{/snippet}
{#snippet ratifyName(s: Schemas['Member'])}{s.last_name} {s.first_name}{/snippet}
{#snippet ratifyAdmitted(s: Schemas['Member'])}{date(s.admitted_on)}{/snippet}
{#snippet comingName(c: Schemas['ComingOfAge'])}
	<button type="button" class="text-left hover:underline" onclick={() => onopen(c.membership_id)}>
		{c.member_number} · {c.last_name}
		{c.first_name}
	</button>
{/snippet}
{#snippet comingBirth(c: Schemas['ComingOfAge'])}{date(c.birth_date)}{/snippet}
{#snippet comingCategory(c: Schemas['ComingOfAge'])}{categoryName(types, c.category)}{/snippet}
{#snippet comingMenu(c: Schemas['ComingOfAge'])}
	<RowMenu
		name={`${c.last_name} ${c.first_name}`}
		actions={[
			{
				label: m.coming_change({ category: categoryName(types, c.proposed_category) }),
				onselect: () => promote(c)
			}
		]}
	/>
{/snippet}

{#if toRatify.length > 0}
	<PageSection title={m.ratify_title()}>
		{#snippet description()}{m.ratify_description()}{/snippet}
		<div class="flex flex-col gap-3">
			<DataTable
				rows={toRatify}
				key={(s) => s.id}
				name={(s) => `${s.last_name} ${s.first_name}`}
				label={m.ratify_title()}
				columns={ratifyColumns}
				bind:selected
			/>
			<div class="grid gap-3 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="ratify-ref">{m.apps_ref()}</Field.FieldLabel>
					<Input id="ratify-ref" bind:value={ref} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="ratify-on">{m.apps_decided_on()}</Field.FieldLabel>
					<DatePicker id="ratify-on" bind:value={on} />
				</Field.Field>
			</div>
			{#if error}<ErrorAlert message={error} />{/if}
		</div>
		<div class="flex flex-wrap items-center gap-2">
			<Button disabled={selected.length === 0 || !ref.trim()} onclick={ratify}>
				{m.ratify_submit()}
			</Button>
		</div>
	</PageSection>
{/if}

{#if lapsing.length > 0}
	<PageSection title={m.lapsing_title()}>
		{#snippet description()}{m.lapsing_description()}{/snippet}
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
	</PageSection>
{/if}

{#if comingOfAge.length > 0}
	<PageSection title={m.coming_title()}>
		{#snippet description()}{m.coming_description()}{/snippet}
		<div class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<DataTable
				rows={comingOfAge}
				key={(c) => c.membership_id}
				name={(c) => `${c.last_name} ${c.first_name}`}
				label={m.coming_title()}
				columns={comingColumns}
				menu={comingMenu}
			/>
		</div>
	</PageSection>
{/if}
