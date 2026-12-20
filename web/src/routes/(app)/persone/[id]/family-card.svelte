<script lang="ts">
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import UserPlusIcon from '@lucide/svelte/icons/user-plus';
	import { api, UserError, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import GuardianRights, {
		defaultRights,
		type Rights
	} from '#lib/components/person/guardian-rights.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox from '#lib/components/app/combobox.svelte';
	import { searchPersons, type Found } from '#lib/search.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';

	type Link = Schemas['FamilyLink'];
	let { person, family }: { person: Schemas['Person']; family: Schemas['Family'] } = $props();

	/** Finestra aperta: nuova tutela (come tutore o come minore), permessi o chiusura. */
	type Mode =
		| { kind: 'add'; role: 'guardian' | 'ward' }
		| { kind: 'rights'; link: Link }
		| { kind: 'end'; link: Link };
	let mode = $state<Mode | null>(null);
	// separato da mode: il contenuto resta mentre la finestra si chiude
	let dialogOpen = $state(false);
	let rights = $state<Rights>(defaultRights());
	let endReason = $state<Schemas['EndReason']>('other');
	let picked = $state<Schemas['PersonRow'] | null>(null);

	const kindLabel = {
		parent: m.guardian_kind_parent,
		legal_guardian: m.guardian_kind_legal_guardian,
		other: m.guardian_kind_other
	};
	const reasonLabel = {
		majority: m.guardian_end_majority,
		restriction: m.guardian_end_restriction,
		death: m.guardian_end_death,
		other: m.guardian_end_other
	};
	const limits = (l: Link) =>
		[
			!l.can_view && m.guardian_no_view(),
			!l.can_enroll && m.guardian_no_enroll(),
			!l.can_pay && m.guardian_no_pay(),
			!l.receives_communications && m.guardian_no_communications(),
			!l.can_sign && m.guardian_no_sign()
		].filter((x) => x !== false);

	function open(next: Mode) {
		mode = next;
		dialogOpen = true;
		picked = null;
		endReason = 'other';
		rights =
			next.kind === 'rights'
				? {
						kind: next.link.kind,
						can_view: next.link.can_view,
						can_enroll: next.link.can_enroll,
						can_pay: next.link.can_pay,
						receives_communications: next.link.receives_communications,
						can_sign: next.link.can_sign,
						restriction_note: next.link.restriction_note ?? null,
						valid_from: next.link.valid_from
					}
				: defaultRights();
	}

	// chiunque tranne la persona stessa
	const others = async (q: string, signal: AbortSignal) =>
		(await searchPersons(q, signal)).filter((i) => i.value !== person.id);

	// FormDialog aspetta, mostra l'errore, chiude e ricarica
	function submit() {
		const current = mode;
		if (!current) return Promise.resolve();
		if (current.kind === 'add') {
			if (!picked) return Promise.reject(new UserError(m.family_pick_person()));
			const other = picked.id;
			const [guardian_id, ward_id] =
				current.role === 'guardian' ? [other, person.id] : [person.id, other];
			return api('/guardianships', {
				method: 'POST',
				body: { guardian_id, ward_id, ...rights } satisfies Schemas['NewGuardianship']
			});
		}
		if (current.kind === 'rights')
			return api(`/guardianships/${current.link.id}`, { method: 'PUT', body: rights });
		return api(`/guardianships/${current.link.id}/ending`, {
			method: 'POST',
			body: { end_reason: endReason } satisfies Schemas['EndGuardianship']
		});
	}

	const fullName = (l: Link) => `${l.first_name} ${l.last_name}`;
	const columns: Column<Link>[] = [
		{ label: m.members_person(), cell: personCell, primary: true },
		{ label: m.guardian_kind(), cell: kindCell }
	];

	const newPersonHref = (role: 'guardian' | 'ward') =>
		`${resolve('/(app)/persone/nuova')}?${role === 'guardian' ? 'tutore_di' : 'minore_di'}=${person.id}`;
</script>

{#snippet personCell(l: Link)}
	<span class="flex flex-col gap-1">
		<a
			class="truncate font-medium underline-offset-4 hover:underline"
			href={resolve('/(app)/persone/[id]', { id: l.person_id })}>{fullName(l)}</a
		>
		{#if l.valid_to}
			<span class="text-xs">
				{m.guardian_ended({
					date: date(l.valid_to),
					reason: l.end_reason ? reasonLabel[l.end_reason]() : ''
				})}
			</span>
		{:else if limits(l).length > 0}
			<span class="flex flex-wrap gap-1">
				{#each limits(l) as limit (limit)}
					<Badge variant="outline">{limit}</Badge>
				{/each}
			</span>
		{/if}
	</span>
{/snippet}
{#snippet kindCell(l: Link)}<Badge variant="secondary">{kindLabel[l.kind]()}</Badge>{/snippet}
{#snippet menu(l: Link)}
	{#if !l.valid_to}
		<RowMenu
			name={fullName(l)}
			actions={[
				{ label: m.guardian_edit_rights(), onselect: () => open({ kind: 'rights', link: l }) },
				{ label: m.guardian_end(), onselect: () => open({ kind: 'end', link: l }) }
			]}
		/>
	{/if}
{/snippet}

{#snippet links(title: string, items: Link[])}
	{#if items.length > 0}
		<div class="flex flex-col gap-2">
			<h3 class="text-sm font-medium text-muted-foreground">{title}</h3>
			<!-- le tutele in corso prima, quelle chiuse in grigio sotto -->
			<DataTable
				rows={[...items.filter((l) => !l.valid_to), ...items.filter((l) => l.valid_to)]}
				key={(l) => l.id}
				name={fullName}
				label={title}
				muted={(l) => !!l.valid_to}
				{columns}
				{menu}
			/>
		</div>
	{/if}
{/snippet}
<PageSection bare title={m.family_title()}>
	{#snippet action()}
		<Button size="sm" variant="outline" onclick={() => open({ kind: 'add', role: 'guardian' })}>
			<PlusIcon data-icon="inline-start" />
			{m.family_add_guardian()}
		</Button>
		<Button size="sm" variant="outline" onclick={() => open({ kind: 'add', role: 'ward' })}>
			<PlusIcon data-icon="inline-start" />
			{m.family_add_ward()}
		</Button>
	{/snippet}
	{#if family.guardians.length === 0 && family.wards.length === 0}
		<EmptyState compact title={m.family_empty()} />
	{/if}
	{@render links(m.family_guardians(), family.guardians)}
	{@render links(m.family_wards(), family.wards)}
</PageSection>

<FormDialog
	bind:open={dialogOpen}
	title={mode?.kind === 'add'
		? mode.role === 'guardian'
			? m.family_add_guardian()
			: m.family_add_ward()
		: mode?.kind === 'rights'
			? m.guardian_edit_rights()
			: m.guardian_end()}
	description={mode && mode.kind !== 'add' ? fullName(mode.link) : undefined}
	submitLabel={mode?.kind === 'end' ? m.guardian_end() : m.save()}
	destructive={mode?.kind === 'end'}
	onsubmit={submit}
>
	{#if mode?.kind === 'add' && !picked}
		<Field.Field>
			<Field.FieldLabel for="family-search">{m.family_search()}</Field.FieldLabel>
			<Combobox
				id="family-search"
				search={others}
				onchange={(item) => (picked = (item as Found<Schemas['PersonRow']> | null)?.row ?? null)}
			/>
		</Field.Field>
		<Button variant="link" class="self-start px-0" href={newPersonHref(mode.role)}>
			<UserPlusIcon data-icon="inline-start" />
			{m.family_new_person()}
		</Button>
	{:else if mode?.kind === 'end'}
		<Field.Field>
			<Field.FieldLabel for="end-reason">{m.guardian_end_reason()}</Field.FieldLabel>
			<Choice
				id="end-reason"
				items={Object.entries(reasonLabel).map(([value, label]) => ({ value, label: label() }))}
				bind:value={() => endReason, (v) => (endReason = v as Schemas['EndReason'])}
			/>
			<Field.FieldDescription>{m.guardian_end_hint()}</Field.FieldDescription>
		</Field.Field>
	{:else if mode}
		{#if picked}
			<p class="text-sm">
				<span class="font-medium">{picked.first_name} {picked.last_name}</span>
				<Button variant="link" size="sm" onclick={() => (picked = null)}>
					{m.family_change_person()}
				</Button>
			</p>
		{/if}
		<GuardianRights bind:rights />
	{/if}
</FormDialog>
