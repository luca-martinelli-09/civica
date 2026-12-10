<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import PageSections from '#lib/components/app/page-sections.svelte';
	import BrandingCard from './branding-card.svelte';
	import ContactChannelsCard from './contact-channels-card.svelte';
	import DocumentTypesCard from './document-types-card.svelte';
	import FamilySignupCard from './family-signup-card.svelte';
	import LanguageCard from './language-card.svelte';
	import LegalEntitiesCard from './legal-entities-card.svelte';
	import ModulesCard from './modules-card.svelte';
	import OfferTypesCard from './offer-types-card.svelte';
	import RelationTypesCard from './relation-types-card.svelte';
	import RelationshipTypesCard from './relationship-types-card.svelte';
	import SeasonsCard from './seasons-card.svelte';
	import HolidaysCard from './holidays-card.svelte';
	import SpacesCard from './spaces-card.svelte';
	import TaskStatusesCard from './task-statuses-card.svelte';
	import TermsCard from './terms-card.svelte';
	import UnitsCard from './units-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const tabs = [
		{ id: 'ente', label: m.settings_tab_entity() },
		{ id: 'struttura', label: m.settings_tab_structure() },
		{ id: 'attivita', label: m.nav_activities() },
		{ id: 'anagrafica', label: m.settings_tab_registry() }
	];
	let tab = $state('ente');
</script>

<svelte:head>
	<title>{m.nav_organization()} · {m.app_name()}</title>
</svelte:head>

<PageHeader title={m.nav_organization()} description={m.org_description()} />

<PageSections label={m.settings_sections()} {tabs} bind:current={tab} />

<div class="grid items-start gap-x-10 gap-y-6 xl:grid-cols-2">
	{#if tab === 'ente'}
		<div class="col-span-full"><LegalEntitiesCard structure={data.structure} /></div>
		<BrandingCard branding={data.branding} />
		<div class="flex flex-col gap-6">
			<LanguageCard language={data.language} />
			<FamilySignupCard enabled={data.site.family_signup} />
			<ModulesCard hidden={data.me.hidden_modules} />
		</div>
	{:else if tab === 'struttura'}
		<div class="col-span-full"><UnitsCard structure={data.structure} /></div>
		<SeasonsCard seasons={data.structure.seasons} />
		<HolidaysCard />
		<div class="col-span-full"><SpacesCard spaces={data.spaces} structure={data.structure} /></div>
		<div class="col-span-full">
			<TermsCard labels={data.terms} units={data.structure.units} />
		</div>
	{:else if tab === 'attivita'}
		<div class="col-span-full">
			<OfferTypesCard types={data.offerTypes} inherited={data.inherited} taxRules={data.taxRules} />
		</div>
		{#if data.taskStatuses}<TaskStatusesCard statuses={data.taskStatuses} />{/if}
	{:else if tab === 'anagrafica'}
		<RelationshipTypesCard types={data.relationshipTypes} />
		<RelationTypesCard types={data.relationTypes} />
		<DocumentTypesCard types={data.documentTypes} />
		{#if data.channels}<ContactChannelsCard list={data.channels} />{/if}
	{/if}
</div>
