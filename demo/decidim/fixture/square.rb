catalog = STDOUT.dup
STDOUT.reopen(File::NULL, "w")
require_relative "boot"

def publish(component, title, description, terms)
  proposal = Decidim::Proposals::Proposal.new(component: component, title: { "en" => title },
                                            body: { "en" => description }, published_at: Time.current,
                                            taxonomies: terms)
  proposal.add_coauthor(component.organization)
  proposal.save!
  proposal
end

def term(org, name, parent = nil)
  Decidim::Taxonomy.create!(organization: org, parent: parent, name: { "en" => name })
end

def records
  ActiveRecord::Base.uncached do
    [Decidim::Proposals::Proposal, Decidim::Proposals::ProposalVote, Decidim::Like].to_h do |model|
      [model.table_name, model.unscoped.order(:id).map(&:attributes)]
    end
  end
end

square = { "en" => "Ipê Square" }
org = Decidim::Organization.create!(name: square, host: "square.example.test", default_locale: "en",
                                    available_locales: %w[en], time_zone: "UTC", reference_prefix: "IPE")
space = Decidim::ParticipatoryProcess.create!(organization: org, title: square, subtitle: square,
                                              short_description: square, description: square,
                                              slug: "ipe-square", start_date: Date.yesterday, published_at: Time.current)
step = space.steps.create!(title: { "en" => "Ideas" }, active: true)
component = space.components.create!(name: { "en" => "Proposals" }, manifest_name: "proposals", published_at: Time.current)
actions = %w[votes_enabled likes_enabled creation_enabled]
component.update!(step_settings: { step.id.to_s => actions.index_with(true) })
settings = component.reload.current_settings
abort "Participation disabled" unless actions.all? { |action| settings.public_send(action) }

provides = term(org, "Provides")
missing = term(org, "Missing")
seat = term(org, "Seating", provides)
publish(component, "New bench", "Seating in full sun", [seat, term(org, "Shade", missing)])
bench = publish(component, "New bench", "Shaded seating", [seat, term(org, "Shade", provides)])
publish(component, "Fountain", "Drinking water", [term(org, "Drinking water", provides)])
neighbor = Decidim::User.create!(organization: org, email: "neighbor@example.test", nickname: "neighbor",
                                 name: "Neighbor", tos_agreement: true, confirmed_at: Time.current,
                                 password: SecureRandom.hex(24) + "!Ab2")
Decidim::Proposals::VoteProposal.call(bench, neighbor)
Decidim::Like.create!(resource: bench, author: neighbor)
baseline = records
abort "Missing control records" unless baseline.values.map(&:size) == [3, 1, 1]

client = ActionDispatch::Integration::Session.new(Rails.application)
client.host! org.host
client.post "/api", params: { query: File.read("proposals.graphql") }, as: :json
abort "Decidim API failed" unless client.response.status == 200
catalog.puts(JSON.generate(client.response.parsed_body))
catalog.flush

abort "Unexpected input to Decidim" unless STDIN.read(1).nil?
abort "Participation changed" unless records == baseline
catalog.puts("unchanged")
