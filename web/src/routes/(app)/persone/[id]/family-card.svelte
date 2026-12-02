<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import UserPlusIcon from '@lucide/svelte/icons/user-plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import GuardianRights, {
		defaultRights,
		type Rights
	} from '#lib/components/person/guardian-rights.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox from '#lib/components/app/combobox.svelte';
	import { searchPersons, type Found } from '#lib/search.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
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
	let pending = $state(false);
	let error = $state<string | null>(null);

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
	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());

	function open(next: Mode) {
		mode = next;
		dialogOpen = true;
		error = null;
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
						restriction_note: next.link.restriction_note ?? null
					}
				: defaultRights();
	}

	// chiunque tranne la persona stessa
	const others = async (q: string, signal: AbortSignal) =>
		(await searchPersons(q, signal)).filter((i) => i.value !== person.id);

	async function run(action: () => Promise<unknown>) {
		pending = true;
		error = null;
		try {
			await action();
			dialogOpen = false;
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			pending = false;
		}
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		const current = mode;
		if (!current) return;
		if (current.kind === 'add' && picked) {
			const other = picked.id;
			const [guardian_id, ward_id] =
				current.role === 'guardian' ? [other, person.id] : [person.id, other];
			run(() =>
				api('/guardianships', {
					method: 'POST',
					body: { guardian_id, ward_id, ...rights } satisfies Schemas['NewGuardianship']
				})
			);
		} else if (current.kind === 'rights') {
			run(() => api(`/guardianships/${current.link.id}`, { method: 'PUT', body: rights }));
		} else if (current.kind === 'end') {
			run(() =>
				api(`/guardianships/${current.link.id}/end`, {
					method: 'POST',
					body: { end_reason: endReason } satisfies Schemas['EndGuardianship']
				})
			);
		}
	}

	const newPersonHref = (role: 'guardian' | 'ward') =>
		`${resolve('/(app)/persone/nuova')}?${role === 'guardian' ? 'tutore_di' : 'minore_di'}=${person.id}`;
</script>

{#snippet links(title: string, items: Link[])}
	{@const active = items.filter((l) => !l.valid_to)}
	{@const ended = items.filter((l) => l.valid_to)}
	{#if items.length > 0}
		<div class="flex flex-col gap-2">
			<h3 class="text-sm font-medium text-muted-foreground">{title}</h3>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each active as link (link.id)}
					<li class="flex items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<a
								class="truncate font-medium underline-offset-4 hover:underline"
								href={resolve('/(app)/persone/[id]', { id: link.person_id })}
								>{link.first_name} {link.last_name}</a
							>
							<div class="flex flex-wrap gap-1">
								<Badge variant="secondary">{kindLabel[link.kind]()}</Badge>
								{#each limits(link) as limit (limit)}
									<Badge variant="outline">{limit}</Badge>
								{/each}
							</div>
						</div>
						<DropdownMenu.Root>
							<DropdownMenu.Trigger>
								{#snippet child({ props })}
									<Button
										{...props}
										variant="ghost"
										size="icon"
										aria-label={m.guardian_actions({
											name: `${link.first_name} ${link.last_name}`
										})}
									>
										<EllipsisIcon />
									</Button>
								{/snippet}
							</DropdownMenu.Trigger>
							<DropdownMenu.Content align="end">
								<DropdownMenu.Group>
									<DropdownMenu.Item onSelect={() => open({ kind: 'rights', link })}>
										{m.guardian_edit_rights()}
									</DropdownMenu.Item>
									<DropdownMenu.Item onSelect={() => open({ kind: 'end', link })}>
										{m.guardian_end()}
									</DropdownMenu.Item>
								</DropdownMenu.Group>
							</DropdownMenu.Content>
						</DropdownMenu.Root>
					</li>
				{/each}
				{#each ended as link (link.id)}
					<li class="flex flex-col px-3 py-2 text-sm text-muted-foreground">
						<span>{link.first_name} {link.last_name}</span>
						<span class="text-xs">
							{m.guardian_ended({
								date: date(link.valid_to ?? ''),
								reason: link.end_reason ? reasonLabel[link.end_reason]() : ''
							})}
						</span>
					</li>
				{/each}
			</ul>
		</div>
	{/if}
{/snippet}

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.family_title()}</h2></Card.Title>
		{#if family.guardians.length === 0 && family.wards.length === 0}
			<Card.Description>{m.family_empty()}</Card.Description>
		{/if}
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		{@render links(m.family_guardians(), family.guardians)}
		{@render links(m.family_wards(), family.wards)}
	</Card.Content>
	<Card.Footer class="flex flex-wrap gap-2">
		<Button variant="outline" onclick={() => open({ kind: 'add', role: 'guardian' })}>
			<PlusIcon data-icon="inline-start" />
			{m.family_add_guardian()}
		</Button>
		<Button variant="outline" onclick={() => open({ kind: 'add', role: 'ward' })}>
			<PlusIcon data-icon="inline-start" />
			{m.family_add_ward()}
		</Button>
	</Card.Footer>
</Card.Root>

<Dialog.Root bind:open={dialogOpen}>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto sm:max-w-lg">
		<form class="flex flex-col gap-4" onsubmit={submit}>
			<Dialog.Header>
				<Dialog.Title>
					{#if mode?.kind === 'add'}
						{mode.role === 'guardian' ? m.family_add_guardian() : m.family_add_ward()}
					{:else if mode?.kind === 'rights'}
						{m.guardian_edit_rights()}
					{:else if mode?.kind === 'end'}
						{m.guardian_end()}
					{/if}
				</Dialog.Title>
				{#if mode && mode.kind !== 'add'}
					<Dialog.Description>
						{mode.link.first_name}
						{mode.link.last_name}
					</Dialog.Description>
				{/if}
			</Dialog.Header>

			{#if error}<ErrorAlert message={error} />{/if}

			{#if mode?.kind === 'add' && !picked}
				<Field.Field>
					<Field.FieldLabel for="family-search">{m.family_search()}</Field.FieldLabel>
					<Combobox
						id="family-search"
						search={others}
						onchange={(item) =>
							(picked = (item as Found<Schemas['PersonRow']> | null)?.row ?? null)}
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

			{#if mode && (mode.kind !== 'add' || picked)}
				<Dialog.Footer>
					<Button variant="ghost" onclick={() => (dialogOpen = false)}>{m.cancel()}</Button>
					<Button
						type="submit"
						variant={mode.kind === 'end' ? 'destructive' : 'default'}
						disabled={pending}
					>
						{#if pending}<Spinner data-icon="inline-start" />{/if}
						{mode.kind === 'end' ? m.guardian_end() : m.save()}
					</Button>
				</Dialog.Footer>
			{/if}
		</form>
	</Dialog.Content>
</Dialog.Root>
