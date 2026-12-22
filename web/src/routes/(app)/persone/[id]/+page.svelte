<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ArchiveIcon from '@lucide/svelte/icons/archive';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import TagIcon from '@lucide/svelte/icons/tag';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import FlowerIcon from '@lucide/svelte/icons/flower';
	import TriangleAlertIcon from '@lucide/svelte/icons/triangle-alert';
	import MergeIcon from '@lucide/svelte/icons/merge';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, errorText } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import ContactPointsCard from '#lib/components/contacts/contact-points-card.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { page } from '$app/state';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { countryName } from '#lib/countries.js';
	import { date, dateTime, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { severityLabel, severityVariant } from '#lib/severity.js';
	import AccessCard from './access-card.svelte';
	import CustomFieldsCard from '#lib/components/party/custom-fields-card.svelte';
	import PartyHeader from '#lib/components/party/party-header.svelte';
	import PartyTabs, { type PartyTab } from '#lib/components/party/party-tabs.svelte';
	import DocumentsCard from './documents-card.svelte';
	import IssuedCard from './issued-card.svelte';
	import FamilyCard from './family-card.svelte';
	import CardsCard from './cards-card.svelte';
	import ChargesCard from '#lib/components/party/charges-card.svelte';
	import TaxSummaryCard from './tax-summary-card.svelte';
	import InjuryTable from '#lib/components/injuries/injury-table.svelte';
	import LoansCard from './loans-card.svelte';
	import EnrollmentsCard from './enrollments-card.svelte';
	import LessonsCard from './lessons-card.svelte';
	import StaffCard from './staff-card.svelte';
	import PayeeCard from './payee-card.svelte';
	import PrivacyCard from './privacy-card.svelte';
	import ChannelsCard from '#lib/components/party/notification-channels-card.svelte';
	import ConsentsCard from './consents-card.svelte';
	import DataReviewCard from './data-review-card.svelte';
	import GroupsCard from './groups-card.svelte';
	import RelationsCard from './relations-card.svelte';
	import RelationshipsCard from './relationships-card.svelte';
	import MembershipCard from '#lib/components/party/membership-card.svelte';
	import DocumentsHistory from '#lib/components/party/documents-history.svelte';
	import BookingsCard from './bookings-card.svelte';
	import PassesCard from './passes-card.svelte';
	import TasksCard from './tasks-card.svelte';
	import ContactsCard from '#lib/components/party/contacts-card.svelte';
	import NotesCard from '#lib/components/party/notes-card.svelte';
	import ActivityCard from '#lib/components/party/activity-card.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PartySummary, {
		moneyTile,
		type SummaryTile
	} from '#lib/components/party/party-summary.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import type { PageProps } from './$types';
	import { loadSection, type Section } from './sections.js';

	let { data }: PageProps = $props();
	const p = $derived(data.person);
	const s = $derived(data.summary);
	const hidden = (module: string) => data.me.hidden_modules.includes(module);
	let confirmDelete = $state(false);
	let deceasedOpen = $state(false);
	let deceasedOn = $state(today());
	let restoreError = $state<string | null>(null);

	let confirmation = $state<Confirmation | null>(null);
	/** Azioni che si annullano dalla scheda (ripristino, decesso, fusione, archivio), con la conferma. */
	const act = (action: string, path: string, method: 'POST' | 'PUT' | 'DELETE', detail?: string) =>
		(confirmation = {
			title: action,
			detail: [`${p.first_name} ${p.last_name}`, detail].filter(Boolean).join(' · '),
			action,
			run: () => api(path, { method })
		});
	const undoDeceased = () => act(m.deceased_undo(), `/persons/${p.id}/deceased`, 'DELETE');
	const undoMerge = (merge: { id: string; undo_until: string }) =>
		act(
			m.merge_undo(),
			`/merges/${merge.id}/reversal`,
			'POST',
			m.merge_undo_until({ date: date(merge.undo_until) })
		);
	const recordDeceased = () =>
		api(`/persons/${p.id}/deceased`, { method: 'POST', body: { deceased_on: deceasedOn } });

	async function moveToTrash() {
		await api(`/persons/${p.id}`, { method: 'DELETE' });
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- parte da resolve(), con il tipo
		await goto(`${resolve('/(app)/anagrafica')}?tipo=persone`);
	}

	const restore = () => act(m.trash_restore(), `/persons/${p.id}/restoration`, 'POST');
	const archive = () =>
		act(m.person_archive(), `/persons/${p.id}/archive`, 'PUT', m.person_archived_description());
	const unarchive = () => act(m.person_unarchive(), `/persons/${p.id}/archive`, 'DELETE');

	// i tag: uno per riga nel modulo, suggeriti fra quelli già in uso
	let tagsOpen = $state(false);
	let tagsText = $state('');
	let knownTags = $state<string[]>([]);
	async function editTags() {
		tagsText = p.tags.join('\n');
		tagsOpen = true;
		knownTags = (await api<{ tag: string }[]>('/person-tags')).map((t) => t.tag);
	}
	const saveTags = () =>
		api(`/persons/${p.id}/tags`, {
			method: 'PUT',
			body: {
				tags: tagsText
					.split(/[\n,]/)
					.map((t) => t.trim())
					.filter(Boolean)
			}
		});

	const age = (iso: string) => {
		const birth = new Date(iso);
		const now = new Date();
		const before =
			now.getMonth() < birth.getMonth() ||
			(now.getMonth() === birth.getMonth() && now.getDate() < birth.getDate());
		return now.getFullYear() - birth.getFullYear() - (before ? 1 : 0);
	};
	/** La ricerca dell'elenco con la sezione indicata (nessuna: solo la ricerca, per «← Persone»). */
	function searchWith(section: string | null) {
		const entries = [...page.url.searchParams].filter(([key]) => key !== 'sezione');
		const query = new URLSearchParams(
			section ? [...entries, ['sezione', section]] : entries
		).toString();
		return query ? `?${query}` : '';
	}
	const listSearch = $derived(searchWith(null));
	// le sezioni caricate: quella del `load` e quelle aperte dopo, finché il `load` non si rifà
	let sections = $derived(data.sections);
	let sectionError = $state<string | null>(null);
	const pano = $derived(sections.panoramica);
	// i gruppi con almeno un campo che l'account legge: vanno nella panoramica, con le card di testa
	const customGroups = $derived(
		pano?.groups.filter((g) =>
			g.fields.some((f) => f.active && !pano.custom.hidden.includes(f.key))
		) ?? []
	);
	// ordine fisso: le sezioni senza dati restano, attenuate; spariscono solo i moduli spenti o
	// non permessi. Accanto al nome quante cose ci sono.
	const tabs = $derived<PartyTab[]>([
		{ id: 'panoramica', label: m.person_tab_overview() },
		...(!hidden('members') || s.cards > 0
			? [{ id: 'tesseramento', label: m.person_tab_membership(), count: s.cards }]
			: []),
		{
			id: 'attivita',
			label: m.nav_activities(),
			count:
				s.standing_groups + (s.passes ?? 0) + s.enrollments + (hidden('register') ? 0 : s.lessons)
		},
		{
			id: 'prenotazioni',
			label: m.bookings_title(),
			count: hidden('bookings') ? 0 : (s.bookings ?? 0)
		},
		...(hidden('inventory') ? [] : [{ id: 'inventario', label: m.nav_inventory() }]),
		...(hidden('staff')
			? []
			: [{ id: 'collaborazioni', label: m.person_tab_staff(), count: s.staff }]),
		{ id: 'infortuni', label: m.nav_injuries() },
		{ id: 'pagamenti', label: m.person_tab_payments(), count: s.charges },
		{ id: 'documenti', label: m.person_tab_documents(), count: s.documents },
		{ id: 'famiglia', label: m.person_tab_family(), count: s.family },
		{ id: 'accesso', label: m.person_tab_access() },
		{ id: 'storico', label: m.person_tab_history() },
		{ id: 'registro', label: m.party_tab_changes() }
	]);
	const tab = $derived(
		(tabs.find((t) => t.id === page.url.searchParams.get('sezione'))?.id ?? 'panoramica') as Section
	);
	// una sezione aperta per la prima volta: solo i suoi dati, gli altri restano quelli che sono
	$effect(() => {
		const open = tab;
		if (open in sections) return;
		let stale = false;
		sectionError = null;
		loadSection(open, { id: p.id, me: data.me })
			.then((loaded) => !stale && (sections = { ...sections, ...loaded }))
			.catch((e) => !stale && (sectionError = errorText(e)));
		return () => (stale = true);
	});
	const tabHref = (id: string) =>
		`${resolve('/(app)/persone/[id]', { id: p.id })}${searchWith(id === 'panoramica' ? null : id)}`;
	const address = $derived(
		[p.street, [p.postal_code, p.city, p.province && `(${p.province})`].filter(Boolean).join(' ')]
			.filter(Boolean)
			.join(', ')
	);
	const locality = $derived(
		[p.postal_code, p.city, p.province && `(${p.province})`].filter(Boolean).join(' ')
	);

	// il riassunto della panoramica: un riquadro per sezione, coi numeri del riepilogo
	const summary = $derived.by<SummaryTile[]>(() => {
		const out: SummaryTile[] = [];
		const has = (id: string) => tabs.some((t) => t.id === id);
		if (!hidden('members')) {
			const active = s.membership;
			const covered = active?.covered_until;
			const expired = !!covered && covered < today();
			out.push({
				label: m.person_tab_membership(),
				value: active
					? (active.status_label ?? active.type_name ?? m.members_title())
					: m.person_overview_not_member(),
				sub: covered ? `${m.members_covered()} ${date(covered)}` : undefined,
				alert: expired,
				href: tabHref('tesseramento')
			});
		}
		const running = s.running;
		out.push({
			label: m.nav_activities(),
			value:
				running.length > 0 ? [...new Set(running)].join(', ') : m.person_overview_no_activities(),
			empty: running.length === 0,
			href: tabHref('attivita')
		});
		out.push(moneyTile(s, tabHref('pagamenti')));
		if (has('prenotazioni')) {
			const next = hidden('bookings') ? null : s.next_booking_at;
			out.push({
				label: m.bookings_title(),
				value: next ? dateTime(next) : m.person_overview_no_bookings(),
				empty: !next,
				sub: (next && s.next_booking_space) || undefined,
				href: tabHref('prenotazioni')
			});
		}
		return out;
	});
</script>

<!-- una sezione che si sta caricando, o il suo errore -->
{#snippet pending()}
	{#if sectionError}
		<ErrorAlert message={sectionError} />
	{:else}
		<div class="flex justify-center py-8" role="status"><Spinner /></div>
	{/if}
{/snippet}

{#snippet sectionEmpty(title: string, text: string, href: string, label: string)}
	<PageSection {title}>
		<EmptyState title={text}>
			{#snippet action()}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- href da resolve() -->
				<Button variant="outline" size="sm" {href}>{label}</Button>
			{/snippet}
		</EmptyState>
	</PageSection>
{/snippet}

<svelte:head>
	<title>{p.last_name} {p.first_name} · {data.site.name}</title>
</svelte:head>

<PartyHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}${listSearch}` }]}
	name={`${p.first_name} ${p.last_name}`}
	subject={p}
	photoPath={p.deleted_at || p.merged_into_person_id ? undefined : `/persons/${p.id}/photo`}
>
	{#snippet chips()}
		{#if p.birth_date}<Chip tone="muted">{m.person_age({ age: age(p.birth_date) })}</Chip>{/if}
		{#if p.city}<Chip tone="muted">{p.city}</Chip>{/if}
		{#if p.account_status === 'active'}<Chip>{m.person_has_account()}</Chip>{/if}
		{#if p.deleted_at}<Chip tone="danger"><Trash2Icon />{m.person_in_trash()}</Chip>{/if}
		{#if p.archived_at}<Chip tone="warning"><ArchiveIcon />{m.person_archived()}</Chip>{/if}
		{#each p.tags as tag (tag)}<Chip tone="muted"><TagIcon />{tag}</Chip>{/each}
		{#if p.email}<a
				class="truncate text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
				href="mailto:{p.email}">{p.email}</a
			>{/if}
		{#if p.phone}<a
				class="text-sm text-muted-foreground tabular-nums underline-offset-4 hover:text-foreground hover:underline"
				href="tel:{p.phone}">{p.phone}</a
			>{/if}
	{/snippet}
	{#if !p.deleted_at && !p.merged_into_person_id}
		<Button variant="outline" href={resolve('/(app)/persone/[id]/modifica', { id: p.id })}>
			<PencilIcon data-icon="inline-start" />
			{m.edit()}
		</Button>
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button {...props} variant="outline" size="icon" aria-label={m.person_more()}>
						<EllipsisIcon />
					</Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end">
				<DropdownMenu.Group>
					<DropdownMenu.Item onSelect={() => goto(resolve('/(app)/persone/doppioni'))}>
						<CopyIcon />
						{m.dup_title()}
					</DropdownMenu.Item>
					<DropdownMenu.Item onSelect={editTags}>
						<TagIcon />
						{m.person_tags_edit()}
					</DropdownMenu.Item>
					{#if !p.archived_at}
						<DropdownMenu.Item onSelect={archive}>
							<ArchiveIcon />
							{m.person_archive()}
						</DropdownMenu.Item>
					{/if}
					{#if !p.deceased_on}
						<DropdownMenu.Item onSelect={() => (deceasedOpen = true)}>
							<FlowerIcon />
							{m.deceased_record()}
						</DropdownMenu.Item>
					{/if}
					<DropdownMenu.Item variant="destructive" onSelect={() => (confirmDelete = true)}>
						<Trash2Icon />
						{m.person_trash()}
					</DropdownMenu.Item>
				</DropdownMenu.Group>
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/if}
</PartyHeader>

<div class="flex w-full flex-col gap-4 [&_[data-slot=card]]:[--card-spacing:--spacing(4)]">
	{#if p.merged_into_person_id}
		<Alert.Root>
			<MergeIcon />
			<Alert.Title>{m.merge_merged_banner()}</Alert.Title>
			<Alert.Description>
				<a
					class="underline underline-offset-4"
					href={resolve('/(app)/persone/[id]', { id: p.merged_into_person_id })}
					>{m.merge_open_kept()}</a
				>
			</Alert.Description>
		</Alert.Root>
	{/if}

	{#if p.deceased_on}
		<Alert.Root>
			<FlowerIcon />
			<Alert.Title>{m.deceased_banner({ date: date(p.deceased_on) })}</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.deceased_banner_description()}
				<Button size="sm" variant="outline" onclick={undoDeceased}>{m.deceased_undo()}</Button>
			</Alert.Description>
		</Alert.Root>
	{/if}

	{#each data.merges as merge (merge.id)}
		<Alert.Root>
			<MergeIcon />
			<Alert.Title>
				{m.merge_done_banner({ name: merge.merged_name, date: date(merge.merged_at) })}
			</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.merge_undo_until({ date: date(merge.undo_until) })}
				<Button size="sm" variant="outline" onclick={() => undoMerge(merge)}
					>{m.merge_undo()}</Button
				>
			</Alert.Description>
		</Alert.Root>
	{/each}

	{#if p.archived_at}
		<Alert.Root>
			<ArchiveIcon />
			<Alert.Title>{m.person_archived_banner({ date: date(p.archived_at) })}</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.person_archived_description()}
				<Button size="sm" variant="outline" onclick={unarchive}>{m.person_unarchive()}</Button>
			</Alert.Description>
		</Alert.Root>
	{/if}

	<FormDialog
		bind:open={tagsOpen}
		title={m.person_tags_edit()}
		description={m.person_tags_description()}
		submitLabel={m.save()}
		onsubmit={saveTags}
	>
		<Field.Field>
			<Field.FieldLabel for="person-tags">{m.bulk_tag()}</Field.FieldLabel>
			<Textarea id="person-tags" rows={4} bind:value={tagsText} />
			{#if knownTags.length}
				<Field.FieldDescription>
					{m.person_tags_known({ tags: knownTags.slice(0, 20).join(', ') })}
				</Field.FieldDescription>
			{/if}
		</Field.Field>
	</FormDialog>

	{#if restoreError && !p.deleted_at}
		<div><ErrorAlert message={restoreError} /></div>
	{/if}

	<FormDialog
		bind:open={deceasedOpen}
		title={m.deceased_record()}
		description={m.deceased_description()}
		submitLabel={m.deceased_record()}
		onsubmit={recordDeceased}
	>
		<Field.Field>
			<Field.FieldLabel for="deceased-on">{m.deceased_date()}</Field.FieldLabel>
			<DatePicker id="deceased-on" required bind:value={deceasedOn} />
		</Field.Field>
	</FormDialog>

	{#if p.deleted_at}
		<Alert.Root>
			<Trash2Icon />
			<Alert.Title>{m.person_in_trash()}</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.person_in_trash_description()}
				{#if restoreError}<ErrorAlert message={restoreError} />{/if}
				<Button size="sm" onclick={restore}>{m.trash_restore()}</Button>
			</Alert.Description>
		</Alert.Root>
	{/if}

	<FormDialog
		bind:open={confirmDelete}
		title={m.person_trash_confirm({ name: `${p.first_name} ${p.last_name}` })}
		description={m.person_trash_description()}
		submitLabel={m.person_trash()}
		destructive
		onsubmit={moveToTrash}
	/>

	<PartyTabs {tabs} current={tab} href={tabHref} />

	<!-- una colonna: ogni sezione dispone le sue card in righe di pari altezza -->
	<div class="grid gap-4">
		{#if tab === 'panoramica'}
			{#if !pano}
				{@render pending()}
			{:else}
				{#if pano.checks.length > 0}
					<Alert.Root class="col-span-full">
						<TriangleAlertIcon />
						<Alert.Title>{m.person_checks_title()}</Alert.Title>
						<Alert.Description>
							<ul class="flex flex-col gap-1">
								{#each pano.checks as f (f.check_id)}
									<li class="flex flex-wrap items-center gap-2">
										<Badge variant={severityVariant(f.severity)}>{severityLabel(f.severity)}</Badge>
										{f.message}
									</li>
								{/each}
							</ul>
						</Alert.Description>
					</Alert.Root>
				{/if}
				<!-- i dati di testa in tre card, poi il riassunto delle altre sezioni -->
				<div class="grid items-stretch gap-4 md:grid-cols-2 xl:grid-cols-3">
					<PageSection title={m.person_section_identity()}>
						{#snippet action()}
							{#if p.tax_code_status === 'to_verify'}
								<Badge variant="destructive">
									{m.people_tax_code()}: {m.person_tax_code_to_verify().toLowerCase()}
								</Badge>
							{/if}
						{/snippet}
						<DescList
							items={[
								{ label: m.people_tax_code(), value: p.tax_code },
								{ label: m.person_birth_date(), value: p.birth_date && date(p.birth_date) },
								{
									label: m.person_birth_place(),
									value: [
										p.birth_place,
										p.birth_country && p.birth_country !== 'IT' && countryName(p.birth_country)
									]
										.filter(Boolean)
										.join(', ')
								},
								{ label: m.person_citizenship(), value: countryName(p.citizenship) }
							]}
						/>
					</PageSection>
					<ContactPointsCard
						class="md:order-last md:col-span-2 xl:order-none xl:col-span-1"
						owner={{ person_id: p.id }}
						points={pano.points}
						primary={{ email: p.email, phone: p.phone, emailSuppressed: p.email_suppressed }}
					/>
					<PageSection title={m.person_section_address()}>
						{#if address}
							<address class="text-sm not-italic">
								{#if p.street}{p.street}<br />{/if}{locality}{#if p.country !== 'IT'}<br
									/>{countryName(p.country)}{/if}
							</address>
						{:else}
							<p class="text-sm text-muted-foreground">—</p>
						{/if}
					</PageSection>
					{#each customGroups as group (group.id)}
						<CustomFieldsCard
							{group}
							values={pano.custom.values as Record<string, unknown>}
							hidden={pano.custom.hidden}
							lists={pano.lists}
							save={(values) =>
								api(`/persons/${p.id}/custom`, {
									method: 'PUT',
									body: { values }
								})}
						/>
					{/each}
				</div>
				{#if !p.deleted_at && !p.merged_into_person_id}
					<PartySummary party={p.id} tiles={summary} changesHref={tabHref('registro')} />
				{/if}
			{/if}
		{:else if tab === 'tesseramento'}
			{@const sec = sections.tesseramento}
			{#if !sec}
				{@render pending()}
			{:else}
				{#if sec.membership}
					{@const types = sec.membership.types}
					{#each sec.membership.members as member (member.id)}
						<MembershipCard {member} {types} />
					{:else}
						<PageSection title={m.person_tab_membership()}>
							<EmptyState title={m.person_not_member()} />
						</PageSection>
					{/each}
				{/if}
				<CardsCard cards={sec.cards} />
			{/if}
		{:else if tab === 'attivita'}
			{@const sec = sections.attivita}
			{#if tabs.find((t) => t.id === 'attivita')?.count === 0}
				{@render sectionEmpty(
					m.nav_activities(),
					m.person_empty_activities(),
					resolve('/(app)/offerte'),
					m.person_empty_activities_action()
				)}
			{:else if !sec}
				{@render pending()}
			{:else}
				<!-- due per riga; l'ultima, se dispari, prende tutta la riga -->
				<div
					class="grid items-stretch gap-4 xl:grid-cols-2 xl:[&>*:last-child:nth-child(odd)]:col-span-2"
				>
					{#if sec.enrollments.length > 0}<EnrollmentsCard enrollments={sec.enrollments} />{/if}
					{#if sec.lessons.length > 0}<LessonsCard lessons={sec.lessons} />{/if}
					{#if sec.standingGroups.length > 0}<GroupsCard groups={sec.standingGroups} />{/if}
					{#if sec.passes.length > 0}<PassesCard passes={sec.passes} />{/if}
				</div>
			{/if}
		{:else if tab === 'prenotazioni'}
			{@const sec = sections.prenotazioni}
			{#if !sec}
				{@render pending()}
			{:else if sec.bookings.length === 0}
				{@render sectionEmpty(
					m.bookings_title(),
					m.person_empty_bookings(),
					resolve('/(app)/prenotazioni'),
					m.person_empty_bookings_action()
				)}
			{:else}
				<BookingsCard bookings={sec.bookings} />
			{/if}
		{:else if tab === 'inventario'}
			<LoansCard person={p.id} />
		{:else if tab === 'infortuni'}
			{@const sec = sections.infortuni}
			{#if !sec}
				{@render pending()}
			{:else if !sec.injuries}
				<PageSection title={m.nav_injuries()}
					><EmptyState title={m.error_auth_forbidden()} /></PageSection
				>
			{:else}
				<PageSection bare title={m.nav_injuries()}>
					{#snippet action()}
						<!-- eslint-disable svelte/no-navigation-without-resolve -- parte da resolve(), con la persona -->
						<Button
							size="sm"
							variant="outline"
							href={`${resolve('/(app)/infortuni/nuovo')}?persona=${p.id}`}>{m.inj_new()}</Button
						>
						<!-- eslint-enable svelte/no-navigation-without-resolve -->
					{/snippet}
					<InjuryTable rows={sec.injuries} person={false} />
				</PageSection>
			{/if}
		{:else if tab === 'collaborazioni'}
			{@const staff = sections.collaborazioni?.staff}
			{#if !sections.collaborazioni}
				{@render pending()}
			{:else if !staff}
				<!-- senza il permesso la sezione non ha dati -->
			{:else if tabs.find((t) => t.id === 'collaborazioni')?.count === 0}
				{@render sectionEmpty(
					m.person_tab_staff(),
					m.person_empty_staff(),
					resolve('/(app)/staff'),
					m.person_empty_staff_action()
				)}
			{:else}
				<StaffCard {...staff} />
			{/if}
		{:else if tab === 'pagamenti'}
			{@const sec = sections.pagamenti}
			{#if !sec}
				{@render pending()}
			{:else}
				<ChargesCard
					person={p.id}
					charges={sec.charges}
					payments={sec.payments}
					credit={sec.credit}
					payers={[
						{ id: p.id, name: `${p.first_name} ${p.last_name}` },
						...sec.family.guardians
							.filter((g) => g.can_pay && !g.valid_to)
							.map((g) => ({ id: g.person_id, name: `${g.first_name} ${g.last_name}` }))
					]}
				/>
				<div class="grid items-stretch gap-4 lg:grid-cols-2">
					<TaxSummaryCard person={p.id} />
					<PayeeCard person={p.id} />
				</div>
				<DocumentsHistory party={p.id} />
			{/if}
		{:else if tab === 'documenti'}
			{@const sec = sections.documenti}
			{#if !sec}
				{@render pending()}
			{:else}
				<div class="grid items-stretch gap-4 lg:grid-cols-2">
					<DocumentsCard personId={p.id} documents={sec.documents} />
					<IssuedCard personId={p.id} issued={sec.issued} />
				</div>
				<ConsentsCard
					personId={p.id}
					consents={sec.consents}
					kinds={sec.kinds}
					documents={sec.documents}
				/>
			{/if}
		{:else if tab === 'famiglia'}
			{@const sec = sections.famiglia}
			{#if !sec}
				{@render pending()}
			{:else}
				<div class="grid items-stretch gap-4 xl:grid-cols-3">
					<FamilyCard person={p} family={sec.family} />
					<RelationshipsCard
						person={p}
						relationships={sec.relationships}
						guardians={sec.family.guardians}
						fieldGroups={sec.relationshipFields}
						lists={sec.lists}
					/>
					<RelationsCard person={p} relations={sec.relations} />
				</div>
			{/if}
		{:else if tab === 'accesso'}
			{@const sec = sections.accesso}
			{#if !sec}
				{@render pending()}
			{:else}
				<div class="grid items-stretch gap-4 lg:grid-cols-2">
					<AccessCard person={p} access={sec.access} />
					<PrivacyCard person={p} />
					<ChannelsCard path={`/persons/${p.id}/notification-channels`} channels={sec.channels} />
					<DataReviewCard person={p} reviews={sec.reviews} />
				</div>
			{/if}
		{:else if tab === 'storico'}
			{@const sec = sections.storico}
			{#if !sec}
				{@render pending()}
			{:else}
				{#if sec.tasks}<TasksCard person={{ id: p.id }} tasks={sec.tasks} />{/if}
				<!-- i contatti in tabella hanno bisogno di larghezza, le note sono un elenco stretto -->
				<div class="grid items-stretch gap-4 lg:grid-cols-3">
					<div class="grid lg:col-span-2">
						<ContactsCard
							party={{ kind: 'person', id: p.id, name: `${p.first_name} ${p.last_name}` }}
							logs={sec.logs}
						/>
					</div>
					<NotesCard path={`/parties/${p.id}/notes`} notes={sec.notes} />
				</div>
			{/if}
		{:else if tab === 'registro'}
			<ActivityCard party={p.id} />
		{/if}
	</div>
</div>

<ConfirmDialog bind:confirmation />
